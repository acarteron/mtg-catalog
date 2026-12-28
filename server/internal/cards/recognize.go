package cards

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"unicode/utf8"

	"github.com/acarteron/mtg/server/internal/normalize"
)

// Line is a line of text read on a photo of a card. Top grows downwards, in any unit.
type Line struct {
	Text string
	Top  float64
}

// Match tells how a card was recognized, from the surest to the least sure.
type Match string

const (
	ByNumberAndName Match = "number_and_name"
	ByNumber        Match = "number"
	ByName          Match = "name"
	NoMatch         Match = "none"
)

// Read is what the bottom of the card seems to say. Empty when unread.
type Read struct{ Set, Number, Lang string }

type Recognition struct {
	By         Match
	Read       Read
	Candidates []Resolved // best first
}

const (
	maxCandidates = 100
	// The name is at the top; below come the type and the text, which can hold names of cards.
	nameLines = 4
)

var (
	// "2X2 • FR", also with a star on foils, or another character read for the dot. The name of the
	// artist can be stuck to the language.
	setLine = regexp.MustCompile(`\b([A-Z0-9]{3,5})[^A-Za-z0-9]{1,4}(EN|FR|DE|SP|ES|IT|PT|JP|JA|KR|KO|RU|CS|CT)`)
	// The dot is often lost: "NEOFRDoNATO". Only at the start of the line, and for codes of three.
	setStuck = regexp.MustCompile(`^([A-Za-z0-9]{3})(EN|FR|DE|SP|ES|IT|PT|JP|JA|KR|KO|RU|CS|CT)`)
	// "117/331 U", "U 0117", "0117 U", with or without the space.
	digit         = `[0-9OoIlSBZG|]`
	numberOfTotal = regexp.MustCompile(`(?:^|[^\w/])(` + digit + `{1,4}[a-z]?) ?/ ?(` + digit + `{2,4}) ?([CURMLSTcu])?(?:$|[^\w/])`)
	rarityNumber  = regexp.MustCompile(`(?:^|\s)([CURMLSTBPcu]) ?(` + digit + `{3,4}[a-z]?)(?:$|\s)`)
	numberRarity  = regexp.MustCompile(`(?:^|\s)(` + digit + `{3,4}[a-z]?) ?([CURMLST])(?:$|\s)`)
	copyright     = regexp.MustCompile(`\b(?:19|20)\d\d\b`)

	asDigit = strings.NewReplacer("O", "0", "o", "0", "I", "1", "l", "1", "|", "1", "S", "5", "B", "8", "Z", "2", "G", "6")

	// Codes printed on the cards that Scryfall names otherwise.
	printedLangs = map[string]string{"SP": "es", "JP": "ja", "KR": "ko", "CS": "zhs", "CT": "zht"}
)

// smallestTotal keeps "3/3" and "15/15", power and toughness, from being read as numbers.
const smallestTotal = 30

type printed struct {
	number string
	token  bool
}

type bottom struct {
	sets    []Read // Set and Lang
	numbers []printed
	year    string
}

func readBottom(lines []Line) bottom {
	var b bottom
	for _, l := range lines {
		text := strings.Join(strings.Fields(l.Text), " ")
		for _, m := range append(setLine.FindAllStringSubmatch(text, -1), setStuck.FindAllStringSubmatch(text, -1)...) {
			lang, ok := printedLangs[m[2]]
			if !ok {
				lang = strings.ToLower(m[2])
			}
			b.sets = append(b.sets, Read{Set: strings.ToLower(m[1]), Lang: lang})
		}
		add := func(number, rarity string) {
			// A letter at the end can be a variant: "123a".
			last := len(number) - 1
			suffix := ""
			if c := number[last]; c >= 'a' && c <= 'z' && c != 'l' && c != 'o' {
				number, suffix = number[:last], number[last:]
			}
			if strings.ContainsAny(number, "0123456789") {
				b.numbers = append(b.numbers, printed{asDigit.Replace(number) + suffix, rarity == "T"})
			}
		}
		for _, m := range numberOfTotal.FindAllStringSubmatch(text, -1) {
			if total, err := strconv.Atoi(asDigit.Replace(m[2])); err == nil && total >= smallestTotal {
				add(m[1], m[3])
			}
		}
		for _, m := range rarityNumber.FindAllStringSubmatch(text, -1) {
			add(m[2], m[1])
		}
		for _, m := range numberRarity.FindAllStringSubmatch(text, -1) {
			add(m[1], m[2])
		}
		// "1993-2009": the last year is that of the edition.
		if years := copyright.FindAllString(text, -1); len(years) > 0 {
			b.year = max(b.year, years[len(years)-1])
		}
	}
	return b
}

var lookalikes = map[byte]string{
	'0': "o", 'o': "0", '1': "il", 'i': "1", 'l': "1", '5': "s", 's': "5", '8': "b", 'b': "8", '2': "z", 'z': "2", '6': "g", 'g': "6",
}

// setsLike lists a set code as read, then with one and two characters taken for others.
func setsLike(code string) []string {
	out, step := []string{code}, []string{code}
	for range 2 {
		var next []string
		for _, s := range step {
			for i := range len(s) {
				for _, r := range lookalikes[s[i]] {
					if v := s[:i] + string(r) + s[i+1:]; !slices.Contains(out, v) {
						out, next = append(out, v), append(next, v)
					}
				}
			}
		}
		step = next
	}
	return out[:min(len(out), 24)]
}

// Recognize finds a card from the text read on its photo. hint is the language to prefer when the
// card does not say its own.
func (c Catalog) Recognize(ctx context.Context, lines []Line, hint string) (Recognition, error) {
	hint, err := normalize.Lang(hint)
	if err != nil {
		return Recognition{}, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	b := readBottom(lines)
	out := Recognition{By: NoMatch, Candidates: []Resolved{}}
	if len(b.sets) > 0 {
		out.Read = b.sets[0]
	}
	if len(b.numbers) > 0 {
		out.Read.Number = b.numbers[0].number
	}

	var texts []string
	for _, l := range slices.SortedStableFunc(slices.Values(lines), func(a, b Line) int { return cmp.Compare(a.Top, b.Top) }) {
		if t := Fold(l.Text); t != "" {
			texts = append(texts, t)
		}
	}

	var byNumber *Resolved
	for _, s := range b.sets {
		for _, n := range b.numbers {
			for _, code := range setsLike(s.Set) {
				if n.token {
					// Tokens print the code of their set, but have one of their own at Scryfall.
					code = "t" + code
				}
				found, err := c.Resolve(ctx, code, n.number, s.Lang)
				if errors.Is(err, ErrNotFound) {
					continue
				}
				if err != nil {
					return Recognition{}, err
				}
				if bearsName(found.Card, texts) {
					out.By, out.Candidates = ByNumberAndName, []Resolved{found}
					out.Read = Read{Set: code, Number: n.number, Lang: s.Lang}
					return out, nil
				}
				if byNumber == nil {
					byNumber = &found
				}
			}
		}
	}

	found, lang, err := c.byWholeName(ctx, texts[:min(len(texts), nameLines)])
	if err != nil {
		return Recognition{}, err
	}
	switch {
	case len(found) > 0:
		out.By = ByName
		out.Candidates = rank(found, out.Read, b.year, cmp.Or(out.Read.Lang, lang, hint))
	case byNumber != nil:
		out.By, out.Candidates = ByNumber, []Resolved{*byNumber}
	}
	return out, nil
}

// foldedNames gives every name written on a card.
func foldedNames(card Card) []string {
	names := append(strings.Split(card.Name, " // "), card.Name)
	names = append(names, card.PrintedName)
	names = append(names, strings.Split(card.PrintedName, " // ")...)
	for _, f := range card.Faces {
		names = append(names, f.Name, f.PrintedName)
	}
	for i := range names {
		names[i] = Fold(names[i])
	}
	return slices.DeleteFunc(names, func(n string) bool { return n == "" })
}

// HasName tells whether name is a whole name of the card, in English or as printed.
func (c Card) HasName(name string) bool { return slices.Contains(foldedNames(c), Fold(name)) }

// bearsName tells whether a line starts with a name of the card, give or take a few letters.
func bearsName(card Card, texts []string) bool {
	for _, name := range foldedNames(card) {
		words := strings.Count(name, " ") + 1
		for _, text := range texts {
			start := strings.Fields(text)
			start = start[:min(len(start), words)]
			if distance(strings.Join(start, " "), name) <= utf8.RuneCountInString(name)/5 {
				return true
			}
		}
	}
	return false
}

// distance counts the letters to add, remove or change to go from a to b.
func distance(a, b string) int {
	s, t := []rune(a), []rune(b)
	row := make([]int, len(t)+1)
	for j := range row {
		row[j] = j
	}
	for i := range s {
		diagonal := row[0]
		row[0] = i + 1
		for j := range t {
			cost := diagonal
			if s[i] != t[j] {
				cost++
			}
			diagonal = row[j+1]
			row[j+1] = min(cost, row[j+1]+1, row[j]+1)
		}
	}
	return row[len(t)]
}

// byWholeName returns the printings of the first card whose whole name is one of texts, and the
// language of that name when it is written so in one language only.
func (c Catalog) byWholeName(ctx context.Context, texts []string) ([]Card, string, error) {
	for _, text := range texts {
		// The mana cost, on the same line, can be read as one or two words.
		for range 3 {
			printings, lang, err := c.wholeName(ctx, text)
			if err != nil || len(printings) > 0 {
				return printings, lang, err
			}
			cut := strings.LastIndexByte(text, ' ')
			if cut < 0 {
				break
			}
			text = text[:cut]
		}
	}
	return nil, "", nil
}

// wholeName finds the card that has this folded name, whole.
func (c Catalog) wholeName(ctx context.Context, text string) ([]Card, string, error) {
	if utf8.RuneCountInString(text) < 2 {
		return nil, "", nil
	}
	entries, err := c.Reader.CardsNamed(ctx, text)
	if err != nil || len(entries) == 0 {
		return nil, "", err
	}
	// The same name can be that of two cards in two languages: English goes first.
	i := slices.IndexFunc(entries, func(e NameEntry) bool { return slices.Contains(foldedNames(Card{Name: e.Name}), text) })
	printings, err := c.Reader.CardsByOracle(ctx, entries[max(i, 0)].OracleID)
	if err != nil {
		return nil, "", err
	}
	return printings, languageOf(printings, text), nil
}

// ByName finds a card by its whole name, in any language, and returns a recent printing in lang if
// there is one.
func (c Catalog) ByName(ctx context.Context, name, lang string) (Resolved, error) {
	lang, err := normalize.Lang(lang)
	if err != nil {
		return Resolved{}, fmt.Errorf("%w: %w", ErrInvalid, err)
	}
	printings, _, err := c.wholeName(ctx, Fold(name))
	if err != nil {
		return Resolved{}, err
	}
	found := rank(printings, Read{}, "", lang)
	if len(found) == 0 {
		return Resolved{}, ErrNotFound
	}
	if i := slices.IndexFunc(found, func(r Resolved) bool { return !r.LangFallback }); i >= 0 {
		return found[i], nil
	}
	return found[0], nil
}

// languageOf tells in which language text is a name of the card. Empty: in several.
func languageOf(printings []Card, text string) string {
	lang := ""
	for _, p := range printings {
		if !slices.Contains(foldedNames(p), text) {
			continue
		}
		// Every printing also holds the English name.
		if slices.Contains(foldedNames(englishOnly(p)), text) {
			return "en"
		}
		if lang != "" && lang != p.Lang {
			return ""
		}
		lang = p.Lang
	}
	return lang
}

func englishOnly(c Card) Card {
	out := Card{Name: c.Name}
	for _, f := range c.Faces {
		out.Faces = append(out.Faces, Face{Name: f.Name})
	}
	return out
}

// rank orders the editions of a card by what the bottom of the photo says, then by date.
func rank(printings []Card, read Read, year, lang string) []Resolved {
	editions := map[PrintKey][]Card{}
	for _, p := range printings {
		if !p.Digital {
			editions[p.Key()] = append(editions[p.Key()], p)
		}
	}
	type scored struct {
		Resolved
		number bool
		score  int
	}
	var all []scored
	number := strings.TrimLeft(read.Number, "0")
	sets := setsLike(read.Set)
	for key, same := range editions {
		s := scored{Resolved: pick(same, lang), number: number != "" && strings.TrimLeft(key.Number, "0") == number}
		for _, ok := range []bool{s.number, slices.Contains(sets, key.Set), year != "" && strings.HasPrefix(s.Card.ReleasedAt, year)} {
			if ok {
				s.score++
			}
		}
		all = append(all, s)
	}
	// Before 2014 cards print a number but no set: together with the name it is enough.
	if read.Set == "" && slices.ContainsFunc(all, func(s scored) bool { return s.number }) {
		all = slices.DeleteFunc(all, func(s scored) bool { return !s.number })
	}
	slices.SortFunc(all, func(a, b scored) int {
		return cmp.Or(
			cmp.Compare(b.score, a.score),
			cmp.Compare(b.Card.ReleasedAt, a.Card.ReleasedAt),
			cmp.Compare(a.Card.Set, b.Card.Set),
			cmp.Compare(a.Card.CollectorNumber, b.Card.CollectorNumber),
		)
	})
	out := make([]Resolved, 0, min(len(all), maxCandidates))
	for _, s := range all[:cap(out)] {
		out = append(out, s.Resolved)
	}
	return out
}

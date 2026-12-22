package normalize

import (
	"errors"
	"fmt"
	"strings"
)

var (
	ErrInvalidSet       = errors.New("invalid set")
	ErrInvalidLang      = errors.New("invalid lang")
	ErrInvalidCondition = errors.New("invalid condition")
	ErrInvalidFinish    = errors.New("invalid finish")
	ErrInvalidQuantity  = errors.New("invalid quantity")
	ErrInvalidCurrency  = errors.New("invalid currency")
)

var allowedConditions = map[string]string{
	"NM":  "NM",
	"LP":  "LP",
	"MP":  "MP",
	"HP":  "HP",
	"DMG": "DMG",
}

var allowedFinishes = map[string]string{
	"nonfoil": "nonfoil",
	"foil":    "foil",
	"etched":  "etched",
}

func Set(v string) (string, error) {
	s := strings.ToLower(strings.TrimSpace(v))
	if s == "" {
		return "", ErrInvalidSet
	}
	return s, nil
}

func Lang(v string) (string, error) {
	s := strings.ToLower(strings.TrimSpace(v))
	if s == "" {
		return "en", nil
	}
	// Scryfall codes: two letters, or three ("zhs", "zht", "grc").
	if len(s) != 2 && len(s) != 3 {
		return "", fmt.Errorf("%w: %q", ErrInvalidLang, v)
	}
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c < 'a' || c > 'z' {
			return "", fmt.Errorf("%w: %q", ErrInvalidLang, v)
		}
	}
	return s, nil
}

func Condition(v string) (string, error) {
	s := strings.ToUpper(strings.TrimSpace(v))
	n, ok := allowedConditions[s]
	if !ok {
		return "", fmt.Errorf("%w: %q", ErrInvalidCondition, v)
	}
	return n, nil
}

func Finish(v string) (string, error) {
	s := strings.ToLower(strings.TrimSpace(v))
	n, ok := allowedFinishes[s]
	if !ok {
		return "", fmt.Errorf("%w: %q", ErrInvalidFinish, v)
	}
	return n, nil
}

func Quantity(v int) (int, error) {
	if v <= 0 {
		return 0, fmt.Errorf("%w: %d", ErrInvalidQuantity, v)
	}
	return v, nil
}

func Currency(v string) (string, error) {
	s := strings.ToLower(strings.TrimSpace(v))
	if s == "" {
		return "eur", nil
	}
	if len(s) != 3 {
		return "", fmt.Errorf("%w: %q", ErrInvalidCurrency, v)
	}
	for i := 0; i < len(s); i++ {
		c := s[i]
		if c < 'a' || c > 'z' {
			return "", fmt.Errorf("%w: %q", ErrInvalidCurrency, v)
		}
	}
	return s, nil
}

package cards_test

import (
	"bytes"
	"compress/gzip"
	"context"
	"errors"
	"fmt"
	"io"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/cards"
	"github.com/acarteron/mtg/server/internal/scryfall"
)

type memory struct {
	cards   map[string]cards.Card
	batches []int
	names   []cards.NameEntry
	state   cards.ImportState
	fail    error
}

func newMemory() *memory { return &memory{cards: map[string]cards.Card{}} }

func (m *memory) UpsertCards(_ context.Context, batch []cards.Card) error {
	if m.fail != nil {
		return m.fail
	}
	m.batches = append(m.batches, len(batch))
	for _, c := range batch {
		m.cards[c.ScryfallID] = c
	}
	return nil
}
func (m *memory) ReplaceNames(_ context.Context, n []cards.NameEntry) error {
	m.names = n
	return nil
}
func (m *memory) ImportState(context.Context) (cards.ImportState, error) { return m.state, nil }
func (m *memory) SaveImportState(_ context.Context, s cards.ImportState) error {
	m.state = s
	return nil
}

func line(id int, eur string) string {
	return fmt.Sprintf(`{"id":"s%d","oracle_id":"o","name":"N","lang":"en","set":"x","collector_number":"%d","prices":{"eur":"%s"}}`, id, id, eur)
}

func pack(lines ...string) []byte {
	var b bytes.Buffer
	z := gzip.NewWriter(&b)
	_, _ = io.WriteString(z, strings.Join(lines, "\n"))
	_ = z.Close()
	return b.Bytes()
}

var source = time.Date(2026, 12, 22, 10, 0, 0, 0, time.UTC)

func TestImport_WritesInBatchesAndStampsTheSourceDate(t *testing.T) {
	var lines []string
	for i := range cards.BatchSize + 5 {
		lines = append(lines, line(i, "1.00"))
	}
	m := newMemory()
	r, err := cards.Import(context.Background(), bytes.NewReader(pack(lines...)), source, m)
	if err != nil {
		t.Fatal(err)
	}
	if r.Imported != cards.BatchSize+5 || r.Invalid != 0 || len(m.batches) != 2 || m.batches[1] != 5 {
		t.Fatalf("got %+v, batches %v", r, m.batches)
	}
	if !m.cards["s0"].UpdatedAt.Equal(source) {
		t.Fatalf("updated_at %v", m.cards["s0"].UpdatedAt)
	}
}

func TestImport_Again_UpdatesPricesWithoutDuplicates(t *testing.T) {
	m := newMemory()
	for _, eur := range []string{"1.00", "2.50"} {
		if _, err := cards.Import(context.Background(), bytes.NewReader(pack(line(1, eur))), source, m); err != nil {
			t.Fatal(err)
		}
	}
	if len(m.cards) != 1 || *m.cards["s1"].Prices.EUR != 250 {
		t.Fatalf("got %+v", m.cards)
	}
}

func TestImport_InvalidLinesAreCountedAndSkipped(t *testing.T) {
	m := newMemory()
	r, err := cards.Import(context.Background(), bytes.NewReader(pack(line(1, "1.00"), `{"id":`, "", line(2, "1.00"))), source, m)
	if err != nil || r.Imported != 2 || r.Invalid != 1 {
		t.Fatalf("got %+v, %v", r, err)
	}
}

func TestImport_NothingUsable_Fails(t *testing.T) {
	for _, data := range [][]byte{pack(""), pack("{}", "{}"), []byte("not gzip")} {
		if _, err := cards.Import(context.Background(), bytes.NewReader(data), source, newMemory()); err == nil {
			t.Error("expected error")
		}
	}
}

func TestImport_Truncated_FailsAndKeepsExistingCards(t *testing.T) {
	m := newMemory()
	m.cards["old"] = cards.Card{ScryfallID: "old"}
	m.names = []cards.NameEntry{{Name: "old"}}
	data := pack(line(1, "1.00"), line(2, "1.00"))
	if _, err := cards.Import(context.Background(), bytes.NewReader(data[:len(data)-10]), source, m); err == nil {
		t.Fatal("expected error")
	}
	if _, ok := m.cards["old"]; !ok {
		t.Fatal("existing card lost")
	}
	if len(m.names) != 1 || m.names[0].Name != "old" {
		t.Fatal("a failed import must leave the search names alone")
	}
}

func TestImport_StoreFailure_Stops(t *testing.T) {
	m := newMemory()
	m.fail = errors.New("mongo down")
	if _, err := cards.Import(context.Background(), bytes.NewReader(pack(line(1, "1.00"))), source, m); !errors.Is(err, m.fail) {
		t.Fatalf("got %v", err)
	}
}

type fakeBulk struct {
	updated   time.Time
	data      []byte
	err       error
	described int
	downloads int
}

func (f *fakeBulk) AllCards(context.Context) (scryfall.Bulk, error) {
	f.described++
	return scryfall.Bulk{UpdatedAt: f.updated, DownloadURI: "u"}, f.err
}
func (f *fakeBulk) Download(_ context.Context, _ string, w io.Writer) error {
	f.downloads++
	_, err := w.Write(f.data)
	return err
}

func TestSync_OncePerIntervalAndOnlyWhenTheFileChanged(t *testing.T) {
	now := source
	bulk := &fakeBulk{updated: source, data: pack(line(1, "1.00"))}
	m := newMemory()
	s := cards.Syncer{Bulk: bulk, Store: m, Now: func() time.Time { return now }, Every: 7 * 24 * time.Hour}
	sync := func(wantDescribed, wantDownloads int) {
		t.Helper()
		if err := s.Sync(context.Background()); err != nil {
			t.Fatal(err)
		}
		if bulk.described != wantDescribed || bulk.downloads != wantDownloads {
			t.Fatalf("described %d, downloads %d; want %d, %d", bulk.described, bulk.downloads, wantDescribed, wantDownloads)
		}
	}
	sync(1, 1)
	now = now.Add(6 * 24 * time.Hour)
	sync(1, 1) // not due
	now = now.Add(2 * 24 * time.Hour)
	sync(2, 1) // due, same file
	now = now.Add(8 * 24 * time.Hour)
	bulk.updated = now
	sync(3, 2) // due, new file
	if len(m.names) != 1 || m.names[0].Name != "N" {
		t.Fatalf("search names %+v", m.names)
	}
	m.state.Version--
	sync(4, 3) // stored by an older version of the server: at once, even for the same file
	bulk.updated = now.Add(time.Minute)
	sync(4, 3) // not due
	s.Force = true
	sync(5, 4) // asked for: does not wait
	sync(6, 4) // asked for, but the file is the same
}

func TestSync_Failure_IsRetriedNextTime(t *testing.T) {
	good := pack(line(1, "1.00"))
	bulk := &fakeBulk{updated: source, data: good[:len(good)-10]}
	s := cards.Syncer{Bulk: bulk, Store: newMemory(), Now: func() time.Time { return source }}
	if err := s.Sync(context.Background()); err == nil {
		t.Fatal("expected error")
	}
	bulk.data = good
	if err := s.Sync(context.Background()); err != nil || bulk.downloads != 2 {
		t.Fatalf("got %v after %d downloads", err, bulk.downloads)
	}
}

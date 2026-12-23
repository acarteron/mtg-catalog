package cards

import (
	"bufio"
	"bytes"
	"compress/gzip"
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"os"
	"time"

	"github.com/acarteron/mtg/server/internal/scryfall"
)

const BatchSize = 1000

// StateVersion changes when the stored form does: the cards are then imported again.
const StateVersion = 1

type Store interface {
	UpsertCards(context.Context, []Card) error
	ReplaceNames(context.Context, []NameEntry) error
	ImportState(context.Context) (ImportState, error)
	SaveImportState(context.Context, ImportState) error
}

// ImportState describes the last successful check.
type ImportState struct {
	Version         int       `bson:"version"`
	CheckedAt       time.Time `bson:"checked_at"`
	SourceUpdatedAt time.Time `bson:"source_updated_at"`
	Imported        int       `bson:"imported"`
	Invalid         int       `bson:"invalid"`
}

type Result struct{ Imported, Invalid int }

// Import reads a gzip file with one card per line and stores it by batches. Unreadable cards are
// counted and skipped. On error, the batches already written stay (each card is complete) and the
// search names are left as they were.
func Import(ctx context.Context, src io.Reader, updated time.Time, store Store) (Result, error) {
	var r Result
	var names Names
	z, err := gzip.NewReader(src)
	if err != nil {
		return r, fmt.Errorf("cards import: %w", err)
	}
	batch := make([]Card, 0, BatchSize)
	flush := func() error {
		if len(batch) == 0 {
			return nil
		}
		if err := store.UpsertCards(ctx, batch); err != nil {
			return fmt.Errorf("cards import: %w", err)
		}
		r.Imported += len(batch)
		batch = make([]Card, 0, BatchSize)
		return nil
	}
	lines := bufio.NewReaderSize(z, 1<<16)
	for {
		line, readErr := lines.ReadBytes('\n')
		if readErr != nil && !errors.Is(readErr, io.EOF) {
			return r, fmt.Errorf("cards import: %w", readErr)
		}
		if line = bytes.TrimSpace(line); len(line) > 0 {
			c, err := FromScryfall(line)
			if err != nil {
				if r.Invalid++; r.Invalid <= 5 {
					log.Printf("cards import: skipped: %v", err)
				}
			} else {
				c.UpdatedAt = updated
				batch = append(batch, c)
				names.Add(c)
			}
		}
		if len(batch) == BatchSize || readErr != nil {
			if err := flush(); err != nil {
				return r, err
			}
		}
		if readErr != nil {
			break
		}
	}
	if r.Imported == 0 {
		return r, fmt.Errorf("cards import: no usable card (%d refused)", r.Invalid)
	}
	if err := store.ReplaceNames(ctx, names.Entries()); err != nil {
		return r, fmt.Errorf("cards import: names: %w", err)
	}
	return r, nil
}

type Bulk interface {
	AllCards(context.Context) (scryfall.Bulk, error)
	Download(ctx context.Context, uri string, w io.Writer) error
}

// Syncer keeps the catalogue up to date with Scryfall.
type Syncer struct {
	Bulk  Bulk
	Store Store
	Now   func() time.Time
	// Every is the time between two checks with Scryfall.
	Every time.Duration
	// Force checks now, whatever the date of the last check.
	Force bool
}

// Run looks now, then every hour, whether a sync is due. Scryfall is only called when it is: the
// hour is what a restart or a failure waits at most.
func (s Syncer) Run(ctx context.Context) {
	tick := time.NewTicker(time.Hour)
	defer tick.Stop()
	for {
		if err := s.Sync(ctx); err != nil && ctx.Err() == nil {
			log.Printf("%v (next try in an hour)", err)
		}
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
		}
	}
}

// Sync imports the cards if a check is due and the file has changed since the last one.
func (s Syncer) Sync(ctx context.Context) error {
	state, err := s.Store.ImportState(ctx)
	if err != nil {
		return fmt.Errorf("cards sync: %w", err)
	}
	now := s.Now()
	current := state.Version == StateVersion
	if !s.Force && current && now.Sub(state.CheckedAt) < s.Every {
		return nil
	}
	ctx, cancel := context.WithTimeout(ctx, time.Hour)
	defer cancel()
	bulk, err := s.Bulk.AllCards(ctx)
	if err != nil {
		return fmt.Errorf("cards sync: %w", err)
	}
	if !current || !bulk.UpdatedAt.Equal(state.SourceUpdatedAt) {
		start := time.Now()
		log.Printf("cards sync: importing the file of %s", bulk.UpdatedAt.Format(time.RFC3339))
		r, err := s.fetch(ctx, bulk)
		if err != nil {
			return err
		}
		log.Printf("cards sync: %d cards, %d refused, in %s", r.Imported, r.Invalid, time.Since(start).Round(time.Second))
		state = ImportState{Version: StateVersion, SourceUpdatedAt: bulk.UpdatedAt, Imported: r.Imported, Invalid: r.Invalid}
	} else {
		log.Print("cards sync: already up to date")
	}
	state.CheckedAt = now
	if err := s.Store.SaveImportState(ctx, state); err != nil {
		return fmt.Errorf("cards sync: %w", err)
	}
	return nil
}

// fetch downloads to disk first: the connection must not wait for the database.
func (s Syncer) fetch(ctx context.Context, bulk scryfall.Bulk) (Result, error) {
	f, err := os.CreateTemp("", "scryfall-*.jsonl.gz")
	if err != nil {
		return Result{}, fmt.Errorf("cards sync: %w", err)
	}
	defer os.Remove(f.Name())
	defer f.Close()
	if err := s.Bulk.Download(ctx, bulk.DownloadURI, f); err != nil {
		return Result{}, fmt.Errorf("cards sync: %w", err)
	}
	if _, err := f.Seek(0, io.SeekStart); err != nil {
		return Result{}, fmt.Errorf("cards sync: %w", err)
	}
	return Import(ctx, f, bulk.UpdatedAt, s.Store)
}

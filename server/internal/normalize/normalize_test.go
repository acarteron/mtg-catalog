package normalize_test

import (
	"testing"

	"github.com/acarteron/mtg/server/internal/normalize"
)

func TestSet_NormalizesToLowercase(t *testing.T) {
	got, err := normalize.Set(" MOM ")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if got != "mom" {
		t.Fatalf("got %q want %q", got, "mom")
	}
}

func TestSet_Empty(t *testing.T) {
	_, err := normalize.Set("   ")
	if err == nil {
		t.Fatal("expected error")
	}
}

func TestLang_DefaultsToEN(t *testing.T) {
	got, err := normalize.Lang("")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if got != "en" {
		t.Fatalf("got %q want %q", got, "en")
	}
}

func TestLang_NormalizesAndValidates(t *testing.T) {
	got, err := normalize.Lang(" FR ")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if got != "fr" {
		t.Fatalf("got %q want %q", got, "fr")
	}

	// Scryfall uses three letters for some languages: Chinese, ancient Greek.
	for _, v := range []string{"zhs", "ZHT", "grc"} {
		if _, err := normalize.Lang(v); err != nil {
			t.Fatalf("value %q: unexpected error: %v", v, err)
		}
	}

	for _, v := range []string{"french", "f", "f1", "zh-"} {
		if _, err := normalize.Lang(v); err == nil {
			t.Fatalf("value %q: expected error", v)
		}
	}
}

func TestCondition_ValidatesAllowedValues(t *testing.T) {
	valid := []string{"NM", "LP", "MP", "HP", "DMG", " nm "}
	for _, v := range valid {
		got, err := normalize.Condition(v)
		if err != nil {
			t.Fatalf("value %q: unexpected error: %v", v, err)
		}
		if got == "" {
			t.Fatalf("value %q: got empty", v)
		}
	}

	invalid := []string{"", "MINT", "poor"}
	for _, v := range invalid {
		if _, err := normalize.Condition(v); err == nil {
			t.Fatalf("value %q: expected error", v)
		}
	}
}

func TestFinish_ValidatesAllowedValues(t *testing.T) {
	valid := []string{"nonfoil", "foil", "etched", " FOIL "}
	for _, v := range valid {
		got, err := normalize.Finish(v)
		if err != nil {
			t.Fatalf("value %q: unexpected error: %v", v, err)
		}
		if got == "" {
			t.Fatalf("value %q: got empty", v)
		}
	}

	invalid := []string{"", "glossy"}
	for _, v := range invalid {
		if _, err := normalize.Finish(v); err == nil {
			t.Fatalf("value %q: expected error", v)
		}
	}
}

func TestQuantity_MustBePositive(t *testing.T) {
	got, err := normalize.Quantity(2)
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if got != 2 {
		t.Fatalf("got %d want 2", got)
	}
	if _, err := normalize.Quantity(0); err == nil {
		t.Fatal("expected error for 0")
	}
	if _, err := normalize.Quantity(-1); err == nil {
		t.Fatal("expected error for negative")
	}
}

func TestCurrency_DefaultsToEUR(t *testing.T) {
	got, err := normalize.Currency("")
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if got != "eur" {
		t.Fatalf("got %q want %q", got, "eur")
	}
}

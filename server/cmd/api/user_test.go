package main

import (
	"bytes"
	"context"
	"errors"
	"io"
	"strings"
	"testing"

	"github.com/acarteron/mtg/server/internal/auth"
)

type fakeAccounts struct{ calls []string }

func (f *fakeAccounts) Create(_ context.Context, email, password string) (auth.User, error) {
	f.calls = append(f.calls, "create "+email+" "+password)
	return auth.User{Email: email}, nil
}

func (f *fakeAccounts) SetPassword(_ context.Context, email, password string) error {
	f.calls = append(f.calls, "password "+email+" "+password)
	return nil
}

func (f *fakeAccounts) ResetCode(_ context.Context, email string) (string, error) {
	f.calls = append(f.calls, "reset "+email)
	return "ABCD-EFGH-JKMN", nil
}

func TestManageUser_ResetGivesACodeWithoutAskingAPassword(t *testing.T) {
	f := &fakeAccounts{}
	var out bytes.Buffer
	ask := func() (string, error) { return "", errors.New("asked") }
	if err := manageUser(context.Background(), f, "reset", "a@example.com", ask, &out); err != nil {
		t.Fatal(err)
	}
	if len(f.calls) != 1 || f.calls[0] != "reset a@example.com" || !strings.Contains(out.String(), "ABCD-EFGH-JKMN") {
		t.Errorf("%q, printed %q", f.calls, out.String())
	}
}

func TestManageUser(t *testing.T) {
	for _, action := range []string{"add", "password"} {
		f := &fakeAccounts{}
		var out bytes.Buffer
		ask := func() (string, error) { return "the secret", nil }
		if err := manageUser(context.Background(), f, action, "a@example.com", ask, &out); err != nil {
			t.Fatal(err)
		}
		want := map[string]string{"add": "create", "password": "password"}[action] + " a@example.com the secret"
		if len(f.calls) != 1 || f.calls[0] != want {
			t.Errorf("%s: got %q", action, f.calls)
		}
		if !strings.Contains(out.String(), "a@example.com") || strings.Contains(out.String(), "secret") {
			t.Errorf("%s: printed %q", action, out.String())
		}
	}
}

func TestManageUser_NoPasswordChangesNothing(t *testing.T) {
	f := &fakeAccounts{}
	stop := errors.New("stop")
	ask := func() (string, error) { return "", stop }
	if err := manageUser(context.Background(), f, "add", "a@example.com", ask, io.Discard); !errors.Is(err, stop) || f.calls != nil {
		t.Errorf("got %v, %q", err, f.calls)
	}
}

func TestFirstLine(t *testing.T) {
	for in, want := range map[string]string{
		"a secret\n": "a secret", "a secret\r\nmore\n": "a secret", "no newline": "no newline", " kept \n": " kept ",
	} {
		if got, err := firstLine(strings.NewReader(in)); err != nil || got != want {
			t.Errorf("%q: got %q, %v", in, got, err)
		}
	}
	if _, err := firstLine(strings.NewReader("")); err == nil {
		t.Error("no input: accepted")
	}
}

func TestConfirmed(t *testing.T) {
	answers := func(list ...string) func(string) (string, error) {
		return func(string) (string, error) {
			a := list[0]
			list = list[1:]
			return a, nil
		}
	}
	if got, err := confirmed(answers("same", "same")); err != nil || got != "same" {
		t.Errorf("got %q, %v", got, err)
	}
	if _, err := confirmed(answers("one", "two")); err == nil {
		t.Error("two different passwords: accepted")
	}
}

func TestCommand(t *testing.T) {
	for _, args := range [][]string{{}, {"sync"}, {"user", "add", "a@example.com"}, {"user", "password", "a@example.com"}, {"user", "reset", "a@example.com"}} {
		if _, err := command(args); err != nil {
			t.Errorf("%q: %v", args, err)
		}
	}
	for _, args := range [][]string{{"other"}, {"sync", "x"}, {"user"}, {"user", "add"}, {"user", "drop", "a@example.com"}, {"user", "add", "a", "b"}} {
		if _, err := command(args); err == nil {
			t.Errorf("%q: accepted", args)
		}
	}
}

package main

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"strings"
	"time"

	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/acarteron/mtg/server/internal/config"
	"github.com/acarteron/mtg/server/internal/db"
	"golang.org/x/term"
)

type accounts interface {
	Create(ctx context.Context, email, password string) (auth.User, error)
	SetPassword(ctx context.Context, email, password string) error
	ResetCode(ctx context.Context, email string) (string, error)
}

// user manages accounts from the server itself: whoever can run it needs no invite code.
func user(action, email string) func(context.Context) error {
	return func(ctx context.Context) error {
		cfg, err := config.Load(os.Getenv)
		if err != nil {
			return err
		}
		client, err := db.Connect(ctx, cfg.MongoURI)
		if err != nil {
			return fmt.Errorf("mongo connect: %w", err)
		}
		defer func() { _ = client.Disconnect(context.Background()) }()
		database := client.Database(cfg.MongoDB)
		// The unique index on emails must exist before the first account.
		if err := db.EnsureIndexes(ctx, database); err != nil {
			return fmt.Errorf("mongo indexes: %w", err)
		}
		s := auth.New(auth.NewStore(database), auth.Options{Now: time.Now})
		ask := func() (string, error) { return readPassword(ctx) }
		return manageUser(ctx, s, action, email, ask, os.Stdout)
	}
}

func manageUser(ctx context.Context, a accounts, action, email string, ask func() (string, error), out io.Writer) error {
	if action == "reset" {
		code, err := a.ResetCode(ctx, email)
		if err != nil {
			return err
		}
		_, err = fmt.Fprintf(out, "code for %s: %s\nIt works once, for %d hours, in \"Forgotten password\" on the login screen.\n",
			email, code, int(auth.ResetLife.Hours()))
		return err
	}
	password, err := ask()
	if err != nil {
		return err
	}
	if action == "add" {
		u, err := a.Create(ctx, email, password)
		if err != nil {
			return err
		}
		_, err = fmt.Fprintf(out, "account created: %s\n", u.Email)
		return err
	}
	if err := a.SetPassword(ctx, email, password); err != nil {
		return err
	}
	_, err = fmt.Fprintf(out, "password changed: %s\n", email)
	return err
}

// readPassword asks twice on a terminal, without showing it. Otherwise it reads one line.
func readPassword(ctx context.Context) (string, error) {
	fd := int(os.Stdin.Fd())
	if !term.IsTerminal(fd) {
		return firstLine(os.Stdin)
	}
	return confirmed(func(prompt string) (string, error) { return hidden(ctx, fd, prompt) })
}

func confirmed(ask func(prompt string) (string, error)) (string, error) {
	first, err := ask("Password: ")
	if err != nil {
		return "", err
	}
	again, err := ask("Again: ")
	if err != nil {
		return "", err
	}
	if first != again {
		return "", errors.New("the two passwords differ")
	}
	return first, nil
}

// hidden reads a line without echo. Ctrl-C ends ctx, not the read: the terminal is put back first.
func hidden(ctx context.Context, fd int, prompt string) (string, error) {
	state, err := term.GetState(fd)
	if err != nil {
		return "", err
	}
	fmt.Fprint(os.Stderr, prompt)
	defer fmt.Fprintln(os.Stderr)
	type answer struct {
		text []byte
		err  error
	}
	done := make(chan answer, 1)
	go func() {
		text, err := term.ReadPassword(fd)
		done <- answer{text, err}
	}()
	select {
	case a := <-done:
		return string(a.text), a.err
	case <-ctx.Done():
		_ = term.Restore(fd, state)
		return "", ctx.Err()
	}
}

func firstLine(r io.Reader) (string, error) {
	line, err := bufio.NewReader(r).ReadString('\n')
	if line == "" {
		return "", fmt.Errorf("no password on the input: %w", err)
	}
	if err != nil && !errors.Is(err, io.EOF) {
		return "", err
	}
	return strings.TrimSuffix(strings.TrimSuffix(line, "\n"), "\r"), nil
}

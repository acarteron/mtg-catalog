package auth_test

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/acarteron/mtg/server/internal/auth"
	"github.com/golang-jwt/jwt/v5"
)

const (
	secret   = "a-long-random-secret-for-tests-only"
	invite   = "come-in"
	password = "correct horse battery"
)

type memory map[string]auth.User

func (m memory) CreateUser(_ context.Context, u auth.User) (auth.User, error) {
	if _, ok := m[u.Email]; ok {
		return auth.User{}, auth.ErrEmailTaken
	}
	u.ID = "id-" + u.Email
	m[u.Email] = u
	return u, nil
}
func (m memory) UserByEmail(_ context.Context, email string) (auth.User, error) {
	u, ok := m[email]
	if !ok {
		return auth.User{}, auth.ErrUserNotFound
	}
	return u, nil
}
func (m memory) SetPassword(_ context.Context, email, hash string) error {
	u, ok := m[email]
	if !ok {
		return auth.ErrUserNotFound
	}
	u.PasswordHash = hash
	m[email] = u
	return nil
}

var start = time.Date(2026, 12, 23, 12, 0, 0, 0, time.UTC)

func service(m memory, now *time.Time) *auth.Service {
	return auth.New(m, auth.Options{
		Secret: secret, InviteCode: invite, TokenLife: time.Hour, Now: func() time.Time { return *now },
	})
}

func TestRegisterThenLogin(t *testing.T) {
	now, m := start, memory{}
	s := service(m, &now)
	created, err := s.Register(context.Background(), " Ana@Example.com ", password, invite)
	if err != nil {
		t.Fatal(err)
	}
	stored := m["ana@example.com"]
	if created.User.Email != "ana@example.com" || !created.ExpiresAt.Equal(start.Add(time.Hour)) || !stored.CreatedAt.Equal(start) {
		t.Fatalf("got %+v, stored %+v", created, stored)
	}
	if stored.PasswordHash == "" || strings.Contains(stored.PasswordHash, password) {
		t.Fatalf("hash %q", stored.PasswordHash)
	}

	in, err := s.Login(context.Background(), "ANA@example.com", password)
	if err != nil {
		t.Fatal(err)
	}
	id, err := s.UserID(in.Token)
	if err != nil || id != stored.ID {
		t.Fatalf("got %q, %v", id, err)
	}
}

func TestRegister_Refusals(t *testing.T) {
	now := start
	s := service(memory{"taken@example.com": {}}, &now)
	for _, tc := range []struct {
		email, password, invite string
		want                    error
	}{
		{"a@example.com", password, "wrong", auth.ErrInvite},
		{"a@example.com", password, "", auth.ErrInvite},
		// Without the code, nothing tells whether an address has an account.
		{"taken@example.com", password, "wrong", auth.ErrInvite},
		{"taken@example.com", password, invite, auth.ErrEmailTaken},
		{"not an email", password, invite, auth.ErrInvalid},
		{"Ana <a@example.com>", password, invite, auth.ErrInvalid},
		{strings.Repeat("a", 250) + "@example.com", password, invite, auth.ErrInvalid},
		{"a@example.com", "too short", invite, auth.ErrInvalid},
		{"a@example.com", strings.Repeat("a", 201), invite, auth.ErrInvalid},
	} {
		if _, err := s.Register(context.Background(), tc.email, tc.password, tc.invite); !errors.Is(err, tc.want) {
			t.Errorf("%.30s / %.12s / %s: got %v, want %v", tc.email, tc.password, tc.invite, err, tc.want)
		}
	}
}

func TestRegister_ClosedWithoutInviteCode(t *testing.T) {
	s := auth.New(memory{}, auth.Options{Secret: secret, TokenLife: time.Hour, Now: time.Now})
	if _, err := s.Register(context.Background(), "a@example.com", password, ""); !errors.Is(err, auth.ErrClosed) {
		t.Fatalf("got %v", err)
	}
}

func TestLogin_SameErrorForUnknownUserAndWrongPassword(t *testing.T) {
	now := start
	s := service(memory{}, &now)
	if _, err := s.Register(context.Background(), "a@example.com", password, invite); err != nil {
		t.Fatal(err)
	}
	for _, in := range [][2]string{{"a@example.com", "wrong password"}, {"b@example.com", password}, {"", ""}} {
		if _, err := s.Login(context.Background(), in[0], in[1]); !errors.Is(err, auth.ErrCredentials) {
			t.Errorf("%q: got %v", in[0], err)
		}
	}
}

func TestUserID_RefusesBadTokens(t *testing.T) {
	now := start
	s := service(memory{}, &now)
	in, err := s.Register(context.Background(), "a@example.com", password, invite)
	if err != nil {
		t.Fatal(err)
	}
	claims := jwt.MapClaims{"sub": "x", "exp": start.Add(time.Hour).Unix()}
	sign := func(m jwt.SigningMethod, c jwt.Claims, key any) string {
		out, err := jwt.NewWithClaims(m, c).SignedString(key)
		if err != nil {
			t.Fatal(err)
		}
		return out
	}
	for name, token := range map[string]string{
		"empty":           "",
		"other secret":    sign(jwt.SigningMethodHS256, claims, []byte("another secret")),
		"no signature":    sign(jwt.SigningMethodNone, claims, jwt.UnsafeAllowNoneSignatureType),
		"other algorithm": sign(jwt.SigningMethodHS512, claims, []byte(secret)),
		"no expiry":       sign(jwt.SigningMethodHS256, jwt.MapClaims{"sub": "x"}, []byte(secret)),
		"no user":         sign(jwt.SigningMethodHS256, jwt.MapClaims{"exp": claims["exp"]}, []byte(secret)),
	} {
		if id, err := s.UserID(token); !errors.Is(err, auth.ErrToken) {
			t.Errorf("%s: got %q, %v", name, id, err)
		}
	}
	now = start.Add(time.Hour + time.Second)
	if _, err := s.UserID(in.Token); !errors.Is(err, auth.ErrToken) {
		t.Errorf("expired: got %v", err)
	}
}

func TestPassword_HashesDifferAndVerify(t *testing.T) {
	a, b := auth.HashPassword(password), auth.HashPassword(password)
	if a == b {
		t.Fatal("no salt")
	}
	if !auth.CheckPassword(a, password) || auth.CheckPassword(a, password+"x") {
		t.Fatal("wrong check")
	}
	for _, bad := range []string{"", "plain", "$argon2id$v=19$m=1,t=0,p=0$AA$AA", "$argon2id$v=19$m=19456,t=2,p=1$AA$"} {
		if auth.CheckPassword(bad, password) {
			t.Errorf("accepted hash %q", bad)
		}
	}
}

func TestCreate_WorksWhileRegistrationIsClosed(t *testing.T) {
	m := memory{"taken@example.com": {}}
	s := auth.New(m, auth.Options{Secret: secret, TokenLife: time.Hour, Now: func() time.Time { return start }})
	ctx := context.Background()
	u, err := s.Create(ctx, " Ana@Example.com ", password)
	if err != nil || u.Email != "ana@example.com" || u.ID == "" || !m["ana@example.com"].CreatedAt.Equal(start) {
		t.Fatalf("got %+v, %v", u, err)
	}
	if _, err := s.Login(ctx, "ana@example.com", password); err != nil {
		t.Errorf("login: %v", err)
	}
	for _, tc := range []struct {
		email, password string
		want            error
	}{
		{"taken@example.com", password, auth.ErrEmailTaken},
		{"not an email", password, auth.ErrInvalid},
		{"b@example.com", "too short", auth.ErrInvalid},
	} {
		if _, err := s.Create(ctx, tc.email, tc.password); !errors.Is(err, tc.want) {
			t.Errorf("%s: got %v, want %v", tc.email, err, tc.want)
		}
	}
}

func TestSetPassword(t *testing.T) {
	now, m := start, memory{}
	s := service(m, &now)
	ctx := context.Background()
	if _, err := s.Create(ctx, "ana@example.com", password); err != nil {
		t.Fatal(err)
	}
	if err := s.SetPassword(ctx, "ana@example.com", "too short"); !errors.Is(err, auth.ErrInvalid) {
		t.Errorf("short: got %v", err)
	}
	if err := s.SetPassword(ctx, "nobody@example.com", password); !errors.Is(err, auth.ErrUserNotFound) {
		t.Errorf("unknown: got %v", err)
	}
	if err := s.SetPassword(ctx, " ANA@example.com", "another password"); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Login(ctx, "ana@example.com", password); !errors.Is(err, auth.ErrCredentials) {
		t.Errorf("old password: got %v", err)
	}
	if _, err := s.Login(ctx, "ana@example.com", "another password"); err != nil {
		t.Errorf("new password: %v", err)
	}
}

func TestPassword_LengthLimits(t *testing.T) {
	ctx := context.Background()
	for _, tc := range []struct {
		password string
		ok       bool
	}{
		{strings.Repeat("a", 9), false},
		{strings.Repeat("a", 10), true},
		{strings.Repeat("a", 200), true},
		{strings.Repeat("a", 201), false},
		// Characters count, not bytes.
		{strings.Repeat("é", 9), false},
		{strings.Repeat("é", 200), true},
	} {
		now, m := start, memory{"old@example.com": {}}
		s := service(m, &now)
		_, created := s.Create(ctx, "new@example.com", tc.password)
		changed := s.SetPassword(ctx, "old@example.com", tc.password)
		for action, err := range map[string]error{"create": created, "change": changed} {
			if (err == nil) != tc.ok || (err != nil && !errors.Is(err, auth.ErrInvalid)) {
				t.Errorf("%s with %d of %.2s: got %v, want accepted %v", action, len([]rune(tc.password)), tc.password, err, tc.ok)
			}
		}
	}
}

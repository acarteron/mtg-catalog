// Package auth manages accounts and the tokens that identify them.
package auth

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"errors"
	"fmt"
	"math/big"
	"net/mail"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"github.com/golang-jwt/jwt/v5"
)

var (
	ErrInvalid      = errors.New("invalid request")
	ErrClosed       = errors.New("registration is closed")
	ErrInvite       = errors.New("wrong invite code")
	ErrEmailTaken   = errors.New("email already registered")
	ErrCredentials  = errors.New("wrong email or password")
	ErrToken        = errors.New("invalid or expired token")
	ErrUserNotFound = errors.New("user not found")
	ErrResetCode    = errors.New("wrong or expired code")
)

const minPassword, maxPassword = 10, 200

const (
	// ResetLife leaves the time to pass the code on to someone.
	ResetLife = 24 * time.Hour
	// Without the letters and digits that look alike.
	resetLetters, resetLength = "ABCDEFGHJKMNPQRSTUVWXYZ23456789", 12
)

type User struct {
	ID           string
	Email        string
	PasswordHash string
	CreatedAt    time.Time
}

type Store interface {
	// CreateUser returns the user with its ID, or ErrEmailTaken.
	CreateUser(context.Context, User) (User, error)
	// UserByEmail returns ErrUserNotFound when there is none.
	UserByEmail(context.Context, string) (User, error)
	// SetPassword returns ErrUserNotFound when there is no such user. A reset code no longer works.
	SetPassword(ctx context.Context, email, hash string) error
	// SetReset keeps the hash of the only code that works, or returns ErrUserNotFound.
	SetReset(ctx context.Context, email, code string, ends time.Time) error
	// UseReset sets the password if the code is right and has not ended, once. Otherwise ErrResetCode.
	UseReset(ctx context.Context, email, code, hash string, now time.Time) (User, error)
}

type Options struct {
	Secret string
	// InviteCode is asked at registration. Empty: registration is closed.
	InviteCode string
	TokenLife  time.Duration
	Now        func() time.Time
}

type Service struct {
	store Store
	opt   Options
	// Checked when the user does not exist, so that the answer takes as long.
	decoy string
}

func New(store Store, opt Options) *Service {
	return &Service{store: store, opt: opt, decoy: HashPassword("decoy")}
}

// Session is the proof of a login.
type Session struct {
	Token     string
	ExpiresAt time.Time
	User      User
}

func (s *Service) Register(ctx context.Context, email, password, invite string) (Session, error) {
	// The code comes first: without it, nothing tells whether an address has an account.
	if s.opt.InviteCode == "" {
		return Session{}, ErrClosed
	}
	got, want := sha256.Sum256([]byte(strings.TrimSpace(invite))), sha256.Sum256([]byte(s.opt.InviteCode))
	if subtle.ConstantTimeCompare(got[:], want[:]) != 1 {
		return Session{}, ErrInvite
	}
	u, err := s.Create(ctx, email, password)
	if err != nil {
		return Session{}, err
	}
	return s.open(u)
}

// Create makes an account without invite code, for the administrator of the server.
func (s *Service) Create(ctx context.Context, email, password string) (User, error) {
	email = normalizeEmail(email)
	if a, err := mail.ParseAddress(email); err != nil || a.Address != email || len(email) > 254 {
		return User{}, fmt.Errorf("%w: email", ErrInvalid)
	}
	if err := checkLength(password); err != nil {
		return User{}, err
	}
	return s.store.CreateUser(ctx, User{
		Email: email, PasswordHash: HashPassword(password), CreatedAt: s.opt.Now().UTC(),
	})
}

// SetPassword replaces a password. Tokens already given stay valid until they expire.
func (s *Service) SetPassword(ctx context.Context, email, password string) error {
	if err := checkLength(password); err != nil {
		return err
	}
	return s.store.SetPassword(ctx, normalizeEmail(email), HashPassword(password))
}

// ChangePassword is for the user, who knows the current one.
func (s *Service) ChangePassword(ctx context.Context, email, current, next string) error {
	if err := checkLength(next); err != nil {
		return err
	}
	if _, err := s.Login(ctx, email, current); err != nil {
		return err
	}
	return s.SetPassword(ctx, email, next)
}

// ResetCode makes a code that lets someone who forgot their password choose another one. It is for the
// administrator, who knows who asks: this server sends no mail.
func (s *Service) ResetCode(ctx context.Context, email string) (string, error) {
	var code strings.Builder
	for i := range resetLength {
		if i > 0 && i%4 == 0 {
			code.WriteByte('-')
		}
		n, err := rand.Int(rand.Reader, big.NewInt(int64(len(resetLetters))))
		if err != nil {
			return "", err
		}
		code.WriteByte(resetLetters[n.Int64()])
	}
	err := s.store.SetReset(ctx, normalizeEmail(email), hashCode(code.String()), s.opt.Now().UTC().Add(ResetLife))
	if err != nil {
		return "", err
	}
	return code.String(), nil
}

// Reset changes the password with a code, and logs in. The answer is the same for an unknown address.
func (s *Service) Reset(ctx context.Context, email, code, password string) (Session, error) {
	if err := checkLength(password); err != nil {
		return Session{}, err
	}
	u, err := s.store.UseReset(ctx, normalizeEmail(email), hashCode(code), HashPassword(password), s.opt.Now().UTC())
	if err != nil {
		return Session{}, err
	}
	return s.open(u)
}

// hashCode forgives what goes wrong when a code is copied by hand. The code is random: it needs no slow hash.
func hashCode(code string) string {
	code = strings.ToUpper(strings.Join(strings.FieldsFunc(code, func(r rune) bool { return r == '-' || unicode.IsSpace(r) }), ""))
	sum := sha256.Sum256([]byte(code))
	return hex.EncodeToString(sum[:])
}

func checkLength(password string) error {
	if n := utf8.RuneCountInString(password); n < minPassword || n > maxPassword {
		return fmt.Errorf("%w: the password must have %d to %d characters", ErrInvalid, minPassword, maxPassword)
	}
	return nil
}

func (s *Service) Login(ctx context.Context, email, password string) (Session, error) {
	u, err := s.store.UserByEmail(ctx, normalizeEmail(email))
	if errors.Is(err, ErrUserNotFound) {
		CheckPassword(s.decoy, password)
		return Session{}, ErrCredentials
	}
	if err != nil {
		return Session{}, err
	}
	if !CheckPassword(u.PasswordHash, password) {
		return Session{}, ErrCredentials
	}
	return s.open(u)
}

func (s *Service) open(u User) (Session, error) {
	now := s.opt.Now()
	// Tokens count in seconds.
	expires := now.Add(s.opt.TokenLife).Truncate(time.Second).UTC()
	token, err := jwt.NewWithClaims(jwt.SigningMethodHS256, jwt.RegisteredClaims{
		Subject: u.ID, IssuedAt: jwt.NewNumericDate(now), ExpiresAt: jwt.NewNumericDate(expires),
	}).SignedString([]byte(s.opt.Secret))
	if err != nil {
		return Session{}, err
	}
	return Session{Token: token, ExpiresAt: expires, User: u}, nil
}

// UserID returns the user a token was made for.
func (s *Service) UserID(token string) (string, error) {
	var claims jwt.RegisteredClaims
	_, err := jwt.ParseWithClaims(token, &claims,
		func(*jwt.Token) (any, error) { return []byte(s.opt.Secret), nil },
		jwt.WithValidMethods([]string{"HS256"}), jwt.WithExpirationRequired(), jwt.WithTimeFunc(s.opt.Now))
	if err != nil || claims.Subject == "" {
		return "", ErrToken
	}
	return claims.Subject, nil
}

func normalizeEmail(s string) string { return strings.ToLower(strings.TrimSpace(s)) }

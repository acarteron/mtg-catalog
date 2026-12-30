package api

import (
	"context"
	"net/http"
	"strings"
	"time"

	"github.com/acarteron/mtg/server/internal/auth"
)

type Auth interface {
	Register(ctx context.Context, email, password, invite string) (auth.Session, error)
	Login(ctx context.Context, email, password string) (auth.Session, error)
	ChangePassword(ctx context.Context, email, current, next string) error
	Reset(ctx context.Context, email, code, password string) (auth.Session, error)
	UserID(token string) (string, error)
}

type sessionJSON struct {
	Token     string    `json:"token"`
	ExpiresAt time.Time `json:"expires_at"`
	User      userJSON  `json:"user"`
}

type userJSON struct {
	ID    string `json:"id"`
	Email string `json:"email"`
}

func writeSession(w http.ResponseWriter, status int, s auth.Session) {
	w.Header().Set("Cache-Control", "no-store")
	writeJSON(w, status, sessionJSON{s.Token, s.ExpiresAt, userJSON{s.User.ID, s.User.Email}})
}

func register(a Auth) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Email      string `json:"email"`
			Password   string `json:"password"`
			InviteCode string `json:"invite_code"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		s, err := a.Register(ctx, in.Email, in.Password, in.InviteCode)
		if err != nil {
			fail(w, r, err)
			return
		}
		writeSession(w, http.StatusCreated, s)
	}
}

func login(a Auth) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Email    string `json:"email"`
			Password string `json:"password"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		s, err := a.Login(ctx, in.Email, in.Password)
		if err != nil {
			fail(w, r, err)
			return
		}
		writeSession(w, http.StatusOK, s)
	}
}

// changePassword asks for the current password, which proves more than a token.
func changePassword(a Auth) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Email   string `json:"email"`
			Current string `json:"current_password"`
			New     string `json:"new_password"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		if err := a.ChangePassword(ctx, in.Email, in.Current, in.New); err != nil {
			fail(w, r, err)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	}
}

func resetPassword(a Auth) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		var in struct {
			Email string `json:"email"`
			Code  string `json:"code"`
			New   string `json:"new_password"`
		}
		if !decode(w, r, &in) {
			return
		}
		ctx, cancel := context.WithTimeout(r.Context(), 5*time.Second)
		defer cancel()
		s, err := a.Reset(ctx, in.Email, in.Code, in.New)
		if err != nil {
			fail(w, r, err)
			return
		}
		writeSession(w, http.StatusOK, s)
	}
}

// userHandler is a handler that knows who is calling.
type userHandler func(w http.ResponseWriter, r *http.Request, userID string)

// anyUser is for routes that answer every user alike.
func anyUser(h http.HandlerFunc) userHandler {
	return func(w http.ResponseWriter, r *http.Request, _ string) { h(w, r) }
}

// signedIn lets only requests with a valid token through.
func signedIn(a Auth, next userHandler) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		scheme, token, _ := strings.Cut(r.Header.Get("Authorization"), " ")
		if !strings.EqualFold(scheme, "Bearer") {
			token = ""
		}
		userID, err := a.UserID(token)
		if err != nil {
			w.Header().Set("WWW-Authenticate", "Bearer")
			writeError(w, http.StatusUnauthorized, "unauthorized", "log in first")
			return
		}
		next(w, r, userID)
	}
}

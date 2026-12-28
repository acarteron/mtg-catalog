package api

import (
	"net"
	"net/http"
	"net/netip"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
)

// Attempts to register or log in, per client address.
const (
	AuthAttempts = 20
	AuthWindow   = 15 * time.Minute
)

type limiter struct {
	now     func() time.Time
	mu      sync.Mutex
	clients map[string]window
}

type window struct {
	count int
	ends  time.Time
}

// take counts one attempt and returns how long to wait when there are too many.
func (l *limiter) take(client string) time.Duration {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := l.now()
	w, known := l.clients[client]
	if !known || !now.Before(w.ends) {
		// New windows are the moment to forget the old ones, so the map cannot grow forever.
		for k, old := range l.clients {
			if !now.Before(old.ends) {
				delete(l.clients, k)
			}
		}
		w = window{ends: now.Add(AuthWindow)}
	}
	if w.count >= AuthAttempts {
		return w.ends.Sub(now)
	}
	w.count++
	l.clients[client] = w
	return 0
}

func (l *limiter) guard(next http.HandlerFunc) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if wait := l.take(clientAddress(r)); wait > 0 {
			w.Header().Set("Retry-After", strconv.Itoa(int(wait/time.Second)+1))
			writeError(w, http.StatusTooManyRequests, "rate_limited", "too many attempts, try again later")
			return
		}
		next(w, r)
	}
}

// clientAddress is the peer, or what the proxy says when the peer is on a private network. Only the
// last forwarded address counts: it is the one our proxy wrote.
func clientAddress(r *http.Request) string {
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return r.RemoteAddr
	}
	ip, err := netip.ParseAddr(host)
	if err != nil {
		return host
	}
	ip = ip.Unmap()
	if ip.IsPrivate() || ip.IsLoopback() {
		forwarded := strings.Split(r.Header.Get("X-Forwarded-For"), ",")
		if f, err := netip.ParseAddr(strings.TrimSpace(forwarded[len(forwarded)-1])); err == nil {
			ip = f.Unmap()
		}
	}
	if ip.Is6() {
		// One subscriber owns a whole /64.
		if p, err := ip.WithZone("").Prefix(64); err == nil {
			return p.String()
		}
	}
	return ip.String()
}

// cors lets the pages of the given origins call the API from a browser.
func cors(origins []string, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		origin := r.Header.Get("Origin")
		w.Header().Add("Vary", "Origin")
		allowed := origin != "" && slices.Contains(origins, origin)
		if allowed {
			w.Header().Set("Access-Control-Allow-Origin", origin)
			w.Header().Set("Access-Control-Expose-Headers", "Retry-After")
		}
		if r.Method == http.MethodOptions && r.Header.Get("Access-Control-Request-Method") != "" {
			if !allowed {
				w.WriteHeader(http.StatusForbidden)
				return
			}
			w.Header().Set("Access-Control-Allow-Methods", "GET, POST, PUT, PATCH, DELETE")
			w.Header().Set("Access-Control-Allow-Headers", "Authorization, Content-Type, Idempotency-Key")
			w.Header().Set("Access-Control-Max-Age", "600")
			w.WriteHeader(http.StatusNoContent)
			return
		}
		next.ServeHTTP(w, r)
	})
}

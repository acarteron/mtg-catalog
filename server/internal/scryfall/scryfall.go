// Package scryfall talks to the Scryfall API.
package scryfall

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"time"
)

const BaseURL = "https://api.scryfall.com"

type Client struct {
	base  string
	agent string
	http  *http.Client
}

// New returns a client that identifies itself with agent, as Scryfall requires.
func New(base, agent string) *Client {
	t := http.DefaultTransport.(*http.Transport).Clone()
	t.ResponseHeaderTimeout = 30 * time.Second
	// No global timeout: a download lasts as long as its context allows.
	return &Client{base: base, agent: agent, http: &http.Client{Transport: t}}
}

// Bulk describes a bulk file: gzip, one JSON card per line.
type Bulk struct {
	UpdatedAt   time.Time `json:"updated_at"`
	DownloadURI string    `json:"jsonl_download_uri"`
}

// AllCards describes the file of every card in every language.
func (c *Client) AllCards(ctx context.Context) (Bulk, error) {
	ctx, cancel := context.WithTimeout(ctx, 30*time.Second)
	defer cancel()
	body, err := c.get(ctx, c.base+"/bulk-data/all-cards")
	if err != nil {
		return Bulk{}, err
	}
	defer body.Close()
	var b Bulk
	if err := json.NewDecoder(io.LimitReader(body, 1<<20)).Decode(&b); err != nil {
		return Bulk{}, fmt.Errorf("scryfall bulk data: %w", err)
	}
	if b.DownloadURI == "" || b.UpdatedAt.IsZero() {
		return Bulk{}, errors.New("scryfall bulk data: no download link or date")
	}
	return b, nil
}

// Download copies uri to w. A body shorter than announced is an error.
func (c *Client) Download(ctx context.Context, uri string, w io.Writer) error {
	body, err := c.get(ctx, uri)
	if err != nil {
		return err
	}
	defer body.Close()
	if _, err := io.Copy(w, body); err != nil {
		return fmt.Errorf("scryfall download: %w", err)
	}
	return nil
}

func (c *Client) get(ctx context.Context, uri string) (io.ReadCloser, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, uri, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", c.agent)
	req.Header.Set("Accept", "*/*")
	res, err := c.http.Do(req)
	if err != nil {
		return nil, err
	}
	if res.StatusCode != http.StatusOK {
		_ = res.Body.Close()
		return nil, fmt.Errorf("scryfall: GET %s: %s", uri, res.Status)
	}
	return res.Body, nil
}

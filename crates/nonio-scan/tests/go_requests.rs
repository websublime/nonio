//! Requests sent with Go's `net/http`: a fact only when the client is `net/http`'s by what the code writes and the
//! host of the URL is literal text.

use std::collections::BTreeSet;
use std::rc::Rc;

use nonio_scan::graph_facts;

const MOD: (&str, &str) = ("go.mod", "module example.com/shop\n\ngo 1.22\n");

/// Every request of the repo: `(from, "METHOD host path", exact)`.
fn requests(files: &[(&str, &str)]) -> BTreeSet<(String, String, bool)> {
    let texts: Vec<(String, Rc<str>)> = files.iter().map(|(p, t)| (p.to_string(), Rc::from(*t))).collect();
    graph_facts(&texts)
        .into_values()
        .flat_map(|facts| {
            facts.requests.into_iter().map(|r| {
                assert_eq!(r.via, "vendor:net/http");
                (r.from, format!("{} {} {}", r.method, r.host.unwrap_or_default(), r.url), r.exact)
            })
        })
        .collect()
}

fn set(expected: &[(&str, &str, bool)]) -> BTreeSet<(String, String, bool)> {
    expected.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), *c)).collect()
}

#[test]
fn package_functions_and_urls() {
    let client = r#"package client

import (
	"context"
	"fmt"
	"net/http"
	"strings"
)

const ordersURL = "http://orders:8080/api/orders"

var mutable = "http://mutable:8080/api"

func List() {
	http.Get(ordersURL)
}

func One(id string) {
	http.Get("http://orders:8080/api/orders/" + id + "?full=1")
}

func Items(id string, n int) {
	http.Get(fmt.Sprintf("http://orders:8080/api/orders/%s/items/%d", id, n))
}

func Create(body string) {
	http.Post("http://orders:8080/api/orders", "application/json", strings.NewReader(body))
}

func Remove(ctx context.Context, id string) {
	req, _ := http.NewRequestWithContext(ctx, http.MethodDelete, "http://orders:8080/api/orders/"+id, nil)
	http.DefaultClient.Do(req)
}

func Patch(m string) {
	http.NewRequest("PATCH", "http://orders:8080/api/orders", nil)
	// The method is not written.
	http.NewRequest(m, "http://orders:8080/api/any", nil)
}

func Local() {
	url := "http://billing:9000/invoices"
	http.Head(url)
}

func Port(port int) {
	http.Get(fmt.Sprintf("http://127.0.0.1:%d/health", port))
}

func Root() {
	http.Get("http://billing:9000")
	http.Get("http://billing:9000?x=1")
}

// Decoys: nothing below is a request with a known host.
func Decoys(base, id string) {
	http.Get(base + "/api/orders")
	http.Get("http://" + base + "/api/orders")
	http.Get("http://orders:8080" + id)
	http.Get(fmt.Sprintf("%s/api/orders", base))
	http.Get(fmt.Sprintf("http://orders-%s:8080/api/orders", id))
	http.Get(mutable)
	http.Get("/relative")
	url := "http://billing:9000/first"
	url = base
	http.Get(url)
	again := "http://billing:9000/second"
	p := &again
	_ = p
	http.Get(again)
}
"#;
    let test = r#"package client

import (
	"net/http"
	"testing"
)

func TestSends(t *testing.T) {
	http.Get("http://localhost:8080/health")
}

func TestBuilds(t *testing.T) {
	req, _ := http.NewRequest("GET", "http://orders:8080/api/orders", nil)
	_ = req
}
"#;
    let got = requests(&[MOD, ("client/client.go", client), ("client/client_test.go", test)]);
    let expected = set(&[
        ("client/client.go#List", "GET orders:8080 /api/orders", true),
        ("client/client.go#One", "GET orders:8080 /api/orders/{}", false),
        ("client/client.go#Items", "GET orders:8080 /api/orders/{}/items/{}", false),
        ("client/client.go#Create", "POST orders:8080 /api/orders", true),
        ("client/client.go#Remove", "DELETE orders:8080 /api/orders/{}", false),
        ("client/client.go#Patch", "PATCH orders:8080 /api/orders", true),
        ("client/client.go#Patch", "? orders:8080 /api/any", true),
        ("client/client.go#Local", "HEAD billing:9000 /invoices", true),
        ("client/client.go#Root", "GET billing:9000 /", true),
        ("client/client.go#Port", "GET 127.0.0.1 /health", false),
        // A test sends what it gets, but only builds what it hands to a handler.
        ("client/client_test.go#TestSends", "GET localhost:8080 /health", true),
    ]);
    assert_eq!(got, expected);
}

#[test]
fn clients_by_their_written_type() {
    let api = r#"package api

import (
	"net/http"
	"time"
)

var shared = &http.Client{Timeout: time.Second}

type Service struct {
	http  *http.Client
	other *Fake
}

type Fake struct{}

func (f *Fake) Get(url string) {}

func (s *Service) Field() {
	s.http.Get("http://orders:8080/field")
}

func Param(c *http.Client) {
	c.Get("http://orders:8080/param")
}

func Made() {
	c := &http.Client{}
	c.Post("http://orders:8080/made", "text/plain", nil)
	d := http.Client{}
	d.Head("http://orders:8080/value")
	var e http.Client
	e.Get("http://orders:8080/declared")
}

func Shared() {
	shared.Get("http://orders:8080/shared")
	http.DefaultClient.Get("http://orders:8080/default")
}

// Decoys: `Get` on something that is not net/http's client.
func (s *Service) Decoys(f *Fake, m map[string]string) {
	s.other.Get("http://orders:8080/fake-field")
	f.Get("http://orders:8080/fake-param")
	g := &Fake{}
	g.Get("http://orders:8080/fake-local")
	http := &Fake{}
	http.Get("http://orders:8080/shadowed")
}
"#;
    let other = r#"package other

import http "example.com/shop/api"

func Decoy() {
	http.Param(nil)
}
"#;
    let fake = r#"package fake

import "example.com/shop/fake/http"

func Decoy() {
	http.Get("http://orders:8080/fake-package")
}
"#;
    let pkg = "package http\n\nfunc Get(url string) {}\n";
    let got = requests(&[
        MOD,
        ("api/api.go", api),
        ("other/other.go", other),
        ("fake/fake.go", fake),
        ("fake/http/http.go", pkg),
    ]);
    let expected = set(&[
        ("api/api.go#Service.Field", "GET orders:8080 /field", true),
        ("api/api.go#Param", "GET orders:8080 /param", true),
        ("api/api.go#Made", "POST orders:8080 /made", true),
        ("api/api.go#Made", "HEAD orders:8080 /value", true),
        ("api/api.go#Made", "GET orders:8080 /declared", true),
        ("api/api.go#Shared", "GET orders:8080 /shared", true),
        ("api/api.go#Shared", "GET orders:8080 /default", true),
    ]);
    assert_eq!(got, expected);
}

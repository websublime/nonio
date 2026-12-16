package main

import (
	"fmt"
	"net/http"

	"example.com/shop/internal/audit"
	"example.com/shop/internal/orders"
	mail "example.com/shop/internal/notify"
)

func main() {
	repo := orders.NewRepo()
	svc := orders.NewService(repo, mail.NewSMTP("localhost"), &audit.Log{})
	h := orders.Handler{Service: svc}
	http.HandleFunc("/orders", h.Post)
	fmt.Println(banner())
	run(svc)
}

func banner() string {
	return "shop"
}

func run(svc *orders.Service) {
	_ = svc.Create(orders.Order{ID: "1"})
}

package com.shop.gw;

import org.springframework.web.reactive.function.client.WebClient;

public class BillingClient {
    private final WebClient web;
    private String billing = "http://billing/";

    BillingClient(WebClient.Builder builder) {
        this.web = builder.build();
    }

    public Object invoices() {
        return web.get().uri("http://billing/api/invoices").retrieve();
    }

    public Object pay(long id) {
        return web.post().uri("http://billing:8080/api/invoices/{id}/pay", id).retrieve();
    }

    public Object ghost() {
        return web.get().uri("http://ghost/api/invoices").retrieve();
    }

    public Object later() {
        return web.get().uri(billing + "api/invoices").retrieve();
    }

    void setBilling(String billing) {
        this.billing = billing;
    }
}

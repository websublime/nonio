package com.shop.payments;

import org.springframework.web.client.RestClient;

public class PaymentClient {
    private final RestClient restClient = RestClient.builder().build();

    public void charge() {
        restClient.post().uri("https://api.stripe.com/v1/charges").retrieve();
    }

    public void restock() {
        restClient.post().uri("http://stock/api/restock").retrieve();
    }
}

<script setup lang="ts">
const API = import.meta.env.VITE_API_URL || 'http://localhost:8080';

async function invoices() {
  return fetch(`${API}/api/invoices`);
}

async function order(id: number) {
  return fetch(API + '/api/orders/' + id);
}
</script>

<template>
  <button @click="invoices">Invoices</button>
</template>

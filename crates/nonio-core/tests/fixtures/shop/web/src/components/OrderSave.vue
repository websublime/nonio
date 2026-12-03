<script setup lang="ts">
import { request } from '../api/request';

function jsonRequest(method: string, body: unknown) {
  return { method, body: JSON.stringify(body) };
}

async function save(order: unknown) {
  return request('/orders', jsonRequest('POST', order));
}

async function mirror() {
  return fetch('https://orders.example.com/api/orders');
}
</script>

<template>
  <button @click="save">Save</button>
  <button @click="mirror">Mirror</button>
</template>

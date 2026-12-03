export async function invoices() {
  return fetch('/edge/billing/api/invoices');
}

export async function pay(id) {
  return fetch(`/edge/billing/api/invoices/${id}/pay`, { method: 'POST' });
}

export async function ghost() {
  return fetch('/edge/ghost/api/invoices');
}

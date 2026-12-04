import { Resend } from 'resend';
import { readFileSync } from 'fs';

export async function sendReceipt(to: string) {
  const resend = new Resend(process.env.RESEND_KEY);
  await resend.emails.send({ to, subject: 'Receipt', html: readFileSync('receipt.html', 'utf8') });
}

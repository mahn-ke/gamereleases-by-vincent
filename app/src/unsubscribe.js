import { createHmac } from 'node:crypto';

// Unsubscribe links carry no login: the token is an HMAC of the recipient's address with a
// per-installation salt. It is deterministic and never expires, and stops working when the
// account's address changes (later mails carry the new link).
export function unsubscribeToken(salt, email) {
    return createHmac('sha256', salt).update(String(email).trim().toLowerCase()).digest('base64url');
}

export function unsubscribeUrl(baseUrl, salt, user) {
    if (!user.email) return null;
    return `${baseUrl}/unsubscribe/${encodeURIComponent(user.username)}/${unsubscribeToken(salt, user.email)}`;
}

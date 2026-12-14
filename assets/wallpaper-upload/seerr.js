// Seerr requests from Spotlight: the address and API key are checked by the TV against Seerr
// and saved there only. The page never gets the key back.
import { loadInfo } from './storage.js';

const element = (id) => document.getElementById(id);
const token = location.pathname.split('/')[1];
const form = element('seerr-form');
const forget = element('seerr-forget');
const state = element('seerr-state');
const status = element('status');
let busy = false;

function message(text, error = false) {
  status.textContent = text;
  status.classList.toggle('error', error);
}

function ready(saved) {
  form.hidden = saved;
  forget.hidden = !saved;
  state.textContent = saved
    ? 'Seerr is connected. Hold OK on a Spotlight title that isn’t in your library to request it.'
    : 'Hold OK on a Spotlight title that isn’t in your library to request it from Seerr. ' +
      'Enter Seerr’s address and an API key (Seerr → Settings → General); the key ' +
      'is saved on the TV only and never shown again.';
}

async function save(body) {
  const response = await fetch('seerr/key', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'X-Luma-Upload': token },
    body: JSON.stringify(body),
  });
  const result = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(result.error || 'Something went wrong');
  return result;
}

loadInfo(fetch)
  .then((info) => ready(Boolean(info.seerr)))
  .catch(() => ready(false));

form.addEventListener('submit', async (event) => {
  event.preventDefault();
  const key = element('seerr-key');
  const server = element('seerr-server');
  if (!key.value.trim() || !server.value.trim() || busy) return;
  busy = true;
  message('Checking with Seerr…');
  try {
    await save({ key: key.value, server: server.value });
    key.value = '';
    ready(true);
    message('Seerr connected.');
  } catch (error) {
    message(error.message, true);
  } finally {
    busy = false;
  }
});

forget.addEventListener('click', async () => {
  if (busy || !confirm('Remove the Seerr key from the TV?')) return;
  await save({ key: '', server: '' }).catch(() => {});
  ready(false);
  message('Seerr key removed.');
});

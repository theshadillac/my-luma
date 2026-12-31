// The page's logic without the page: kept apart so it can be tested in Node.

export async function loadListing(fetcher) {
  const response = await fetcher('apps.json', { cache: 'no-store' });
  if (!response.ok) throw new Error('Apps unavailable');
  return checkListing(await response.json());
}

export function checkListing(listing) {
  if (
    !Array.isArray(listing?.apps) ||
    typeof listing.install?.state !== 'string' ||
    !Number.isInteger(listing.limit)
  ) {
    throw new Error('Invalid app list');
  }
  return listing;
}

export function formatSize(bytes) {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

// What the install line says for each state the TV reports.
export function describeInstall(install) {
  const name = install.package?.name ?? '';
  switch (install.state) {
    case 'installing':
      if (install.step === 'verifying') return `Checking ${name}…`;
      if (install.step === 'installing') return `Installing ${name}…`;
      return `Homebrew Channel is copying ${name}… ${install.percent}%`;
    case 'installed':
      return `${name} ${install.package.version} is installed.`;
    case 'failed':
      return install.package
        ? `${name} wasn’t installed: ${install.error}`
        : `The install didn’t start: ${install.error}`;
    default:
      return '';
  }
}

export function filterApps(apps, query) {
  const text = query.trim().toLowerCase();
  if (!text) return apps;
  return apps.filter(
    (app) => app.title.toLowerCase().includes(text) || app.id.toLowerCase().includes(text),
  );
}

// A link typed without a scheme is taken as https.
export function normalizeLink(text) {
  const link = text.trim();
  return link && !link.includes('://') ? `https://${link}` : link;
}

// The × beside a text box: shown while the box has text, and a tap empties it and leaves the
// box focused for the next entry.
export function clearable(input, clear) {
  const update = () => {
    clear.hidden = !input.value;
  };
  input.addEventListener('input', update);
  clear.addEventListener('click', () => {
    input.value = '';
    update();
    input.focus();
  });
  update();
}

async function send(fetcher, route, init) {
  const response = await fetcher(route, { method: 'POST', ...init });
  const result = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(result.error || 'The TV could not do that.');
  return result;
}

// The token in the address is the session's capability; writes repeat it as a header.
export function post(fetcher, token, route, body, signal) {
  return send(fetcher, route, {
    headers: { 'Content-Type': 'application/json', 'X-Luma-Token': token },
    body: JSON.stringify(body),
    signal,
  });
}

export function upload(fetcher, token, file, signal) {
  return send(fetcher, 'upload', {
    headers: { 'Content-Type': 'application/octet-stream', 'X-Luma-Token': token },
    body: file,
    signal,
  });
}

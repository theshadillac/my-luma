import {
  checkListing,
  clearable,
  describeInstall,
  filterApps,
  formatSize,
  loadListing,
  normalizeLink,
  post,
  upload,
} from './apps.js';

const element = (id) => document.getElementById(id);
const status = element('status');
const progress = element('progress');
const token = location.pathname.split('/')[1];
let listing;
let busy = false;
let ended = false;
let noticeId;
let confirming;
let poll;

function message(text, error = false) {
  status.textContent = text;
  status.classList.toggle('error', error);
}

function button(text, className, action) {
  const control = document.createElement('button');
  control.type = 'button';
  control.textContent = text;
  if (className) control.className = className;
  control.disabled = busy || ended;
  control.addEventListener('click', action);
  return control;
}

function renderApps() {
  const apps = filterApps(listing.apps, element('search').value);
  element('apps-heading').textContent = `Installed apps (${listing.apps.length})`;
  element('apps').replaceChildren(
    ...apps.map((app) => {
      const item = document.createElement('li');
      item.className = 'app';
      const text = document.createElement('span');
      text.className = 'text';
      const name = document.createElement('strong');
      name.textContent = app.title;
      const detail = document.createElement('small');
      detail.textContent = [app.id, app.version, app.hidden ? 'Hidden' : '']
        .filter(Boolean)
        .join(' · ');
      text.append(name, detail);
      const actions = document.createElement('span');
      actions.className = 'actions';
      actions.append(
        button('Open', 'secondary', () =>
          act(
            'open',
            app,
            `Opening ${app.title} on your TV…`,
            `${app.title} is opening on your TV. This page closes when Lume goes to the background.`,
          ),
        ),
        button(app.hidden ? 'Show' : 'Hide', 'secondary', () =>
          app.hidden
            ? act('show', app, 'Showing…', `${app.title} is back in your apps.`)
            : act('hide', app, 'Hiding…', `${app.title} is hidden. It stays installed.`),
        ),
      );
      if (app.removable) {
        // A second press confirms, so a stray tap cannot uninstall an app.
        const again = confirming === app.id;
        actions.append(
          button(again ? 'Press again' : 'Uninstall', 'danger', () => {
            if (confirming !== app.id) {
              confirming = app.id;
              renderApps();
              setTimeout(() => {
                if (confirming === app.id) {
                  confirming = undefined;
                  renderApps();
                }
              }, 4000);
              return;
            }
            confirming = undefined;
            act('uninstall', app, `Uninstalling ${app.title}…`, '');
          }),
        );
      }
      item.append(text, actions);
      return item;
    }),
  );
  element('empty').hidden = apps.length > 0;
}

function renderInstall() {
  const install = listing.install;
  const card = element('package');
  const ready = install.state === 'ready';
  card.hidden = !ready && install.state !== 'installing';
  if (install.package) {
    element('package-name').textContent = install.package.name;
    element('package-detail').textContent =
      `${install.package.id} · ${install.package.version} · ${formatSize(install.package.size)}`;
  }
  element('install').hidden = !ready;
  const working = install.state === 'installing';
  for (const control of [
    element('get'),
    element('url'),
    element('clear-url'),
    element('file'),
    element('install'),
  ]) {
    control.disabled = busy || ended || working;
  }
  progress.textContent = describeInstall(install);
  progress.classList.toggle('error', install.state === 'failed');
}

function render() {
  renderInstall();
  renderApps();
  if (listing.notice && listing.noticeId !== noticeId) {
    if (noticeId !== undefined) message(listing.notice);
    noticeId = listing.noticeId;
  }
}

function lost() {
  ended = true;
  clearInterval(poll);
  message('The TV closed this page. Open Manage apps from your phone on the TV again.', true);
  if (listing) render();
}

async function request(send, working, timeout = 15000) {
  if (busy || ended) return;
  busy = true;
  render();
  message(working);
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeout);
  try {
    const result = await send(controller.signal);
    listing = checkListing(result);
    return result;
  } catch (error) {
    if (error.name === 'AbortError') {
      message(
        'The TV did not respond in time. Keep the dialog open on your TV and try again.',
        true,
      );
    } else if (error instanceof TypeError) {
      lost();
    } else {
      message(error.message, true);
    }
  } finally {
    clearTimeout(timer);
    busy = false;
    if (listing) render();
  }
}

async function act(route, app, working, done) {
  const result = await request(
    (signal) => post(fetch, token, route, { id: app.id }, signal),
    working,
  );
  // An uninstall's result arrives later, as the TV's notice.
  if (result && done) message(done);
}

function staged(result) {
  if (result) message('Check the name and version, then tap Install.');
}

element('link').addEventListener('submit', async (event) => {
  event.preventDefault();
  const url = normalizeLink(element('url').value);
  if (!url) {
    message('Paste a link to an .ipk file first.', true);
    return;
  }
  // The TV downloads the link itself, which can take a while for a large app.
  staged(
    await request(
      (signal) => post(fetch, token, 'fetch', { url }, signal),
      'Your TV is downloading the link…',
      300000,
    ),
  );
});

element('file').addEventListener('change', async (event) => {
  const [file] = event.currentTarget.files;
  event.currentTarget.value = '';
  if (!file) return;
  if (file.size > listing.limit) {
    message(`${file.name} is larger than ${formatSize(listing.limit)}.`, true);
    return;
  }
  staged(
    await request(
      (signal) => upload(fetch, token, file, signal),
      `Sending ${file.name} to your TV…`,
      300000,
    ),
  );
});

element('install').addEventListener('click', async () => {
  const { sha256, name } = listing.install.package;
  if (await request((signal) => post(fetch, token, 'install', { sha256 }, signal), 'Starting…')) {
    message(`Keep the dialog open on your TV while ${name} installs.`);
  }
});

clearable(element('url'), element('clear-url'));
element('search').addEventListener('input', () => renderApps());

async function refresh() {
  if (busy || ended) return;
  try {
    listing = await loadListing(fetch);
    render();
  } catch (error) {
    if (error instanceof TypeError) lost();
  }
}

loadListing(fetch)
  .then((result) => {
    listing = result;
    noticeId = result.noticeId;
    render();
    poll = setInterval(refresh, 2000);
  })
  .catch(() => {
    message('Could not read the apps on your TV. Close and reopen the dialog.', true);
  });

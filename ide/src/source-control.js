import { icon } from './icons.js';

const $ = id => document.getElementById(id);
const statuses = { '?': 'Untracked', A: 'Added', C: 'Copied', D: 'Deleted', M: 'Modified',
  R: 'Renamed', T: 'Type changed', U: 'Conflict' };
const workingTreeActions = new Set(['switchBranch', 'pull']);
const actionLabels = {
  init: ['Initializing repository…', 'Repository initialized.'], stage: ['Staging changes…', 'Changes staged.'],
  unstage: ['Unstaging changes…', 'Changes unstaged.'], commit: ['Creating commit…', 'Commit created.'],
  switchBranch: ['Switching branches…', 'Branch switched.'], createBranch: ['Creating branch…', 'Branch created.'],
  saveIdentity: ['Saving commit identity…', 'Commit identity saved for this repository.'],
  saveRemote: ['Saving remote…', 'Remote saved.'], fetch: ['Fetching remote…', 'Fetch complete.'],
  pull: ['Pulling upstream changes…', 'Pull complete.'], push: ['Pushing commits…', 'Push complete.']
};

export function sourceControl(api, { before, reconcile, friendly, unsaved }) {
  const dialog = $('git-dialog');
  const controls = $('git-controls');
  const branches = $('git-branches');
  const remotes = $('git-remotes');
  const diff = $('git-diff');
  const patchTitle = $('git-patch-title');
  const message = $('git-message');
  const close = dialog.querySelector('.dialog-close');
  const branchForm = $('git-branch-form');
  const remoteForm = $('git-remote-form');
  const identityForm = $('git-identity-form');
  let state;
  let selection;
  let running = false;
  let diffRequest = 0;

  function feedback(text, failed = false) {
    $('git-feedback').textContent = text;
    $('git-feedback').classList.toggle('git-error', failed);
  }

  function availability() {
    controls.disabled = running;
    close.disabled = running;
    $('git-refresh').disabled = running;
    $('git-init').disabled = running;
    if (state?.state !== 'ready') return;
    const staged = state.changes.some(file => file.area === 'staged');
    const working = state.changes.some(file => file.area === 'working');
    const conflicted = state.changes.some(file => file.code === 'U');
    const current = branches.selectedOptions[0]?.dataset.current === 'true';
    $('git-switch').disabled = current || !branches.value;
    $('git-stage-all').disabled = !working;
    $('git-unstage-all').disabled = !staged;
    $('git-commit').disabled = !staged || conflicted || !message.value.trim();
    $('git-fetch').disabled = !remotes.value;
    $('git-pull').disabled = !state.branch || !state.target;
    $('git-push').disabled = !state.branch || !state.head || (state.remote ? !state.remotes.includes(state.remote) : !remotes.value);
    $('git-pull').title = state.upstream ? 'Fast-forward from ' + state.upstream : 'Pull from the configured upstream';
    $('git-push').title = state.target ? 'Push to ' + state.remote + '/' + state.target.replace(/^refs\/heads\//, '')
      : 'Publish this branch to the selected remote';
  }

  function switchView(history) {
    $('git-changes-view').ariaPressed = String(!history);
    $('git-history-view').ariaPressed = String(history);
    $('git-changes').hidden = history;
    $('git-history').hidden = !history;
    selectDiff(null);
  }

  async function selectDiff(next) {
    const request = ++diffRequest;
    selection = next;
    for (const item of controls.querySelectorAll('[data-diff-area]')) {
      item.ariaPressed = String(next?.area === item.dataset.diffArea && next?.path === item.dataset.diffPath);
    }
    patchTitle.textContent = next?.label || 'Diff';
    patchTitle.title = next?.label || '';
    diff.scrollTo(0, 0);
    if (!next) {
      diff.textContent = 'Select a file or commit to see its diff.';
      return;
    }
    diff.textContent = 'Loading diff…';
    try {
      const patch = await api.gitDiff(next.area, next.path);
      if (request !== diffRequest) return;
      if (!patch) {
        diff.textContent = 'Git reported no line changes.';
        return;
      }
      const content = document.createDocumentFragment();
      const lines = patch.split('\n');
      for (const line of lines.slice(0, 4000)) {
        const kind = line.startsWith('+') && !line.startsWith('+++') ? 'added'
          : line.startsWith('-') && !line.startsWith('---') ? 'removed' : line.startsWith('@@') ? 'hunk' : '';
        if (kind) {
          const span = document.createElement('span');
          span.dataset.line = kind;
          span.textContent = line;
          content.append(span, '\n');
        } else content.append(line + '\n');
      }
      if (lines.length > 4000) content.append('\n[Diff truncated]');
      diff.replaceChildren(content);
    } catch (error) {
      if (request === diffRequest) diff.textContent = friendly(error);
    }
  }

  function rowButton(next, title) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'git-row-button';
    button.title = title;
    button.ariaPressed = 'false';
    button.dataset.diffArea = next.area;
    button.dataset.diffPath = next.path;
    button.addEventListener('click', () => selectDiff(next));
    return button;
  }

  function emptyRow(list, text) {
    const row = document.createElement('li');
    row.className = 'git-list-empty';
    row.textContent = text;
    list.append(row);
  }

  function paintChanges(area) {
    const list = $('git-' + area);
    list.replaceChildren();
    const changes = state.changes.filter(file => file.area === area);
    if (!changes.length) emptyRow(list, area === 'staged' ? 'No staged changes' : 'No working tree changes');
    for (const file of changes) {
      const row = document.createElement('li');
      const label = file.original ? file.original + ' → ' + file.path : file.path;
      const change = rowButton({ area, path: file.path, label }, statuses[file.code] + ' · ' + label);
      const code = document.createElement('span');
      code.className = 'git-code';
      code.dataset.code = file.code;
      code.textContent = file.code;
      code.ariaLabel = statuses[file.code];
      const path = document.createElement('span');
      path.className = 'git-path';
      path.textContent = label;
      change.append(code, path);
      const stage = area === 'working';
      const action = document.createElement('button');
      action.type = 'button';
      action.className = 'icon-button git-row-action';
      action.ariaLabel = (stage ? 'Stage ' : 'Unstage ') + file.path;
      action.title = action.ariaLabel;
      action.append(icon(stage ? 'plus' : 'minus'));
      action.addEventListener('click', () => operate(stage ? 'stage' : 'unstage', { path: file.path }));
      row.append(change, action);
      list.append(row);
    }
  }

  function paintHistory() {
    const list = $('git-history');
    list.replaceChildren();
    if (!state.history.length) emptyRow(list, 'No commits yet');
    for (const commit of state.history) {
      const row = document.createElement('li');
      const hash = commit.hash.slice(0, 8);
      const subject = commit.subject || '(No subject)';
      const button = rowButton({ area: 'commit', path: commit.hash, label: hash + ' · ' + subject }, subject);
      button.classList.add('git-commit-row');
      const heading = document.createElement('span');
      heading.textContent = subject;
      const detail = document.createElement('small');
      detail.textContent = [hash, commit.author, commit.date].join(' · ');
      button.append(heading, detail);
      row.append(button);
      list.append(row);
    }
  }

  function paintRepository() {
    const label = $('git-repository');
    label.textContent = '';
    label.title = '';
    $('git-empty').hidden = state.state === 'ready';
    $('git-init').hidden = state.state !== 'uninitialized';
    controls.hidden = state.state !== 'ready';
    if (state.state !== 'ready') {
      $('git-empty-message').textContent = state.state === 'missing'
        ? 'Install Git for your operating system, then refresh Source Control.'
        : 'Initialize a Git repository in this project folder to start tracking changes.';
      availability();
      return;
    }

    const current = state.branch || 'Detached HEAD';
    const tracking = state.upstream ? ` · ${state.upstream} · ${state.ahead} ahead, ${state.behind} behind`
      : state.target ? ' · Upstream unavailable' : '';
    const location = state.parent ? state.root : state.name;
    label.textContent = `${current}${state.head ? '' : ' · No commits yet'}${tracking} · Repository ${location}`;
    label.title = state.root;
    if (!$('git-identity-options').open) {
      identityForm.elements.author.value = state.author;
      identityForm.elements.email.value = state.email;
    }
    branches.replaceChildren();
    const currentRef = state.branch ? 'refs/heads/' + state.branch : '';
    if (!state.branches.some(branch => branch.ref === currentRef)) {
      const option = new Option(current, '');
      option.dataset.current = 'true';
      branches.add(option);
    }
    for (const [local, title] of [[true, 'Local branches'], [false, 'Remote branches']]) {
      const group = document.createElement('optgroup');
      group.label = title;
      for (const branch of state.branches.filter(branch => branch.local === local)) {
        const option = new Option(branch.name, branch.ref);
        if (branch.ref === currentRef) option.dataset.current = 'true';
        group.append(option);
      }
      if (group.children.length) branches.append(group);
    }
    branches.value = state.branches.some(branch => branch.ref === currentRef) ? currentRef : '';
    const lastRemote = remotes.value;
    remotes.replaceChildren(...(state.remotes.length ? state.remotes.map(name => new Option(name, name))
      : [new Option('No remotes', '')]));
    remotes.value = [lastRemote, state.remote, 'origin', state.remotes[0], ''].find(name =>
      Array.from(remotes.options).some(option => option.value === name));
    paintChanges('staged');
    paintChanges('working');
    paintHistory();
    if (selection) {
      const items = [...controls.querySelectorAll('[data-diff-area]')];
      const match = items.find(item => item.dataset.diffPath === selection.path && item.dataset.diffArea === selection.area)
        || items.find(item => item.dataset.diffPath === selection.path);
      if (match) selectDiff({ ...selection, area: match.dataset.diffArea });
      else selectDiff(null);
    }
    availability();
  }

  async function refresh() {
    state = await api.gitStatus();
    paintRepository();
  }

  async function operate(action, data = {}) {
    if (running) return;
    const focus = document.activeElement;
    const [progress, success] = actionLabels[action] || ['Reading Git status…', ''];
    running = true;
    availability();
    feedback(progress);
    let failure;
    const previousHead = state?.head;
    try {
      await before();
      if ((workingTreeActions.has(action) || action === 'stage') && unsaved()) {
        throw new Error('Close Source Control and save your source edits first.');
      }
      if (action) {
        await api.gitUpdate(action, data);
        if (action === 'commit') message.value = '';
        if (action === 'createBranch') {
          branchForm.reset();
          $('git-branch-options').open = false;
        }
        if (action === 'saveRemote') {
          remoteForm.reset();
          $('git-remote-options').open = false;
        }
        if (action === 'saveIdentity') $('git-identity-options').open = false;
      }
    } catch (error) { failure = friendly(error); }
    try {
      await refresh();
      if (workingTreeActions.has(action) && previousHead !== state.head) await reconcile();
    } catch (error) {
      if (!state) $('git-repository').textContent = 'Repository unavailable';
      failure ||= friendly(error);
    } finally {
      running = false;
      availability();
      if (focus?.isConnected && !focus.matches(':disabled') && focus.getClientRects().length) focus.focus();
      else $('git-refresh').focus();
      feedback(failure || success || (unsaved() ? 'Save your source edits before staging, switching branches, or pulling.' : ''), Boolean(failure));
    }
  }

  $('git-refresh').addEventListener('click', () => operate());
  $('git-init').addEventListener('click', () => operate('init'));
  $('git-changes-view').addEventListener('click', () => switchView(false));
  $('git-history-view').addEventListener('click', () => switchView(true));
  $('git-stage-all').addEventListener('click', () => operate('stage', { path: null }));
  $('git-unstage-all').addEventListener('click', () => operate('unstage', { path: null }));
  $('git-switch').addEventListener('click', () => operate('switchBranch', { ref: branches.value }));
  for (const action of ['fetch', 'pull', 'push']) {
    $('git-' + action).addEventListener('click', () => operate(action, { remote: remotes.value }));
  }
  for (const input of [branches, remotes, message]) input.addEventListener('input', availability);
  $('git-commit-form').addEventListener('submit', event => {
    event.preventDefault();
    operate('commit', { message: message.value });
  });
  branchForm.addEventListener('submit', event => {
    event.preventDefault();
    operate('createBranch', { name: branchForm.elements.branch.value.trim() });
  });
  remoteForm.addEventListener('submit', event => {
    event.preventDefault();
    operate('saveRemote', { name: remoteForm.elements.remote.value.trim(), url: remoteForm.elements.url.value });
  });
  identityForm.addEventListener('submit', event => {
    event.preventDefault();
    operate('saveIdentity', { name: identityForm.elements.author.value, email: identityForm.elements.email.value });
  });
  dialog.addEventListener('cancel', event => { if (running) event.preventDefault(); });
  dialog.addEventListener('close', () => { ++diffRequest; });

  return {
    get running() { return running; },
    open() {
      dialog.showModal();
      return operate();
    },
    reset() {
      state = undefined;
      controls.hidden = true;
      $('git-empty').hidden = true;
      $('git-repository').textContent = '';
      message.value = '';
      branchForm.reset();
      remoteForm.reset();
      $('git-branch-options').open = false;
      $('git-remote-options').open = false;
      $('git-identity-options').open = false;
      switchView(false);
    }
  };
}

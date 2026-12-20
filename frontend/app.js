// Sportpult Frontend: schlank, ohne Build-Schritt. Ruft die Tauri-Commands auf
// und rendert die Antworten. HTML/CSS/JS sind getrennt.

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

function fmtKm(m) {
  return m == null ? '' : (m / 1000).toFixed(1).replace('.', ',') + ' km';
}

function fmtDauer(s) {
  const h = Math.floor(s / 3600);
  const m = Math.round((s % 3600) / 60);
  return h > 0 ? `${h} h ${m} min` : `${m} min`;
}

function fmtTime(iso) {
  if (!iso) return '';
  return iso.replace('T', ' ').replace('Z', '');
}

function setStatus(text) {
  document.getElementById('aktion-status').textContent = text;
}

async function laden() {
  await Promise.all([loadStatus(), loadActivities(), loadAnalysen(), loadZiele(), loadInsights(), loadReviews()]);
}

async function loadStatus() {
  const path = await invoke('db_init');
  document.getElementById('db-status').textContent = 'Datenbank bereit: ' + path;
  const states = await invoke('sync_states');
  const tbody = document.querySelector('#syncstates tbody');
  tbody.textContent = '';
  for (const s of states) {
    const tr = document.createElement('tr');
    for (const v of [s.source, fmtTime(s.last_sync_at), fmtTime(s.last_success_at), s.last_error || '', (s.window_start || '') + ' bis ' + (s.window_end || '')]) {
      const td = document.createElement('td');
      td.textContent = v;
      tr.appendChild(td);
    }
    tbody.appendChild(tr);
  }
}

async function loadActivities() {
  const rows = await invoke('activities_list', { limit: 100 });
  const tbody = document.querySelector('#activities tbody');
  tbody.textContent = '';
  for (const a of rows) {
    const tr = document.createElement('tr');
    for (const v of [fmtTime(a.start_time), a.sport_type, a.source_master, fmtKm(a.distance_m), fmtDauer(a.duration_s), a.calories_kcal ?? '']) {
      const td = document.createElement('td');
      td.textContent = v;
      tr.appendChild(td);
    }
    tbody.appendChild(tr);
  }
}

async function loadAnalysen() {
  const data = await invoke('activities_analyses_list');
  const ul = document.getElementById('analysen');
  ul.textContent = '';
  for (const a of (data.analyses || []).slice(0, 30)) {
    const li = document.createElement('li');
    const kopf = document.createElement('strong');
    kopf.textContent = fmtTime(a.start_time) + ' · ' + a.sport_type;
    li.appendChild(kopf);
    const pre = document.createElement('pre');
    pre.textContent = a.verdict;
    li.appendChild(pre);
    const neu = document.createElement('button');
    neu.textContent = 'Neu bewerten';
    neu.onclick = async () => { await invoke('analysis_regenerate', { activityId: a.activity_id }); await loadAnalysen(); };
    li.appendChild(neu);
    ul.appendChild(li);
  }
  if (!ul.children.length) {
    const li = document.createElement('li');
    li.textContent = 'Noch keine Analysen. Sie entstehen beim nächsten Sync für neue Einheiten.';
    ul.appendChild(li);
  }
}

function fmtZielzeit(s) {
  if (s == null) return '';
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sek = Math.round(s % 60);
  return `${h}:${String(m).padStart(2, '0')}:${String(sek).padStart(2, '0')}`;
}

function parseZielzeit(text) {
  const t = text.trim();
  if (!t) return null;
  const teile = t.split(':').map(Number);
  if (teile.some(Number.isNaN)) return null;
  const [h, m, s = 0] = teile;
  return h * 3600 + m * 60 + s;
}

function zahlOderNull(id) {
  const v = document.getElementById(id).value;
  return v === '' ? null : Number(v);
}

async function loadZiele() {
  const ziele = await invoke('goals_list');
  const ul = document.getElementById('ziele');
  ul.textContent = '';
  for (const z of ziele) {
    const li = document.createElement('li');
    const span = document.createElement('span');
    let text = (z.kind === 'event' ? 'Saisonziel: ' : 'Richtung: ') + z.title;
    if (z.sport_type) text += ' (' + z.sport_type + ')';
    if (z.target_date) text += ', ' + z.target_date;
    if (z.target_time_s) text += ', Zielzeit ' + fmtZielzeit(z.target_time_s);
    const b = z.config && z.config.budget;
    if (b) {
      const teile = [];
      if (b.days_per_week) teile.push(b.days_per_week + ' Tage');
      if (b.hours_min != null || b.hours_max != null) teile.push((b.hours_min ?? '?') + '-' + (b.hours_max ?? '?') + ' h');
      if (teile.length) text += ', Rahmen ' + teile.join(' / ') + ' pro Woche';
    }
    text += z.status === 'active' ? ' ' : ' [' + z.status + '] ';
    span.textContent = text;
    li.appendChild(span);
    if (z.status === 'active') {
      const ok = document.createElement('button');
      ok.textContent = 'Erreicht';
      ok.onclick = async () => { await invoke('goal_set_status', { id: z.id, status: 'reached' }); await loadZiele(); };
      const weg = document.createElement('button');
      weg.textContent = 'Aufgeben';
      weg.onclick = async () => { await invoke('goal_set_status', { id: z.id, status: 'abandoned' }); await loadZiele(); };
      li.appendChild(ok);
      li.appendChild(weg);
    } else {
      const wieder = document.createElement('button');
      wieder.textContent = 'Wieder aktiv';
      wieder.onclick = async () => { await invoke('goal_set_status', { id: z.id, status: 'active' }); await loadZiele(); };
      li.appendChild(wieder);
    }
    ul.appendChild(li);
  }
  if (!ul.children.length) {
    const li = document.createElement('li');
    li.textContent = 'Noch keine Ziele. Ohne Ziel bewertet die Analyse nur allgemein.';
    ul.appendChild(li);
  }
}

function wireZielForm() {
  const form = document.getElementById('ziel-form');
  const art = document.getElementById('ziel-art');
  const sync = () => form.classList.toggle('richtung', art.value === 'direction');
  art.onchange = sync;
  sync();
  form.onsubmit = async (ev) => {
    ev.preventDefault();
    const istEvent = art.value === 'event';
    const km = zahlOderNull('ziel-km');
    const goal = {
      id: null,
      kind: art.value,
      title: document.getElementById('ziel-titel').value,
      sport_type: document.getElementById('ziel-sport').value || null,
      target_date: istEvent ? document.getElementById('ziel-datum').value || null : null,
      target_time_s: istEvent ? parseZielzeit(document.getElementById('ziel-zeit').value) : null,
      distance_m: istEvent && km != null ? km * 1000 : null,
      budget: istEvent ? {
        days_per_week: zahlOderNull('ziel-tage'),
        hours_min: zahlOderNull('ziel-hmin'),
        hours_max: zahlOderNull('ziel-hmax'),
      } : null,
    };
    try {
      await invoke('goal_save', { goal });
      document.getElementById('ziel-status').textContent = 'Ziel gespeichert.';
      form.reset();
      sync();
      await loadZiele();
    } catch (e) {
      document.getElementById('ziel-status').textContent = 'Nicht gespeichert: ' + e;
    }
  };
}

async function loadInsights() {
  const data = await invoke('insights_run');
  const ul = document.getElementById('insights');
  ul.textContent = '';
  for (const ins of data.pending || []) {
    const li = document.createElement('li');
    const span = document.createElement('span');
    span.textContent = '#' + ins.id + ': ' + ins.message + ' ';
    li.appendChild(span);
    const yes = document.createElement('button');
    yes.textContent = 'Annehmen';
    yes.onclick = async () => { await invoke('insight_accept', { id: ins.id }); await loadInsights(); };
    const no = document.createElement('button');
    no.textContent = 'Verwerfen';
    no.onclick = async () => { await invoke('insight_dismiss', { id: ins.id }); await loadInsights(); };
    li.appendChild(yes);
    li.appendChild(no);
    ul.appendChild(li);
  }
  if (!ul.children.length) {
    const li = document.createElement('li');
    li.textContent = 'Keine offenen Insights.';
    ul.appendChild(li);
  }
}

async function loadReviews() {
  const rows = await invoke('reviews_list');
  const ul = document.getElementById('reviews');
  ul.textContent = '';
  for (const r of rows) {
    const li = document.createElement('li');
    const span = document.createElement('span');
    span.textContent = `#${r.id} Aktivität ${r.activity_id}: ${r.candidate_source}/${r.candidate_external_id} (${r.reason}) `;
    li.appendChild(span);
    const yes = document.createElement('button');
    yes.textContent = 'Mergen';
    yes.onclick = async () => { await invoke('review_resolve', { id: r.id, action: 'merged' }); await loadReviews(); };
    const no = document.createElement('button');
    no.textContent = 'Ignorieren';
    no.onclick = async () => { await invoke('review_resolve', { id: r.id, action: 'ignored' }); await loadReviews(); };
    li.appendChild(yes);
    li.appendChild(no);
    ul.appendChild(li);
  }
  if (!ul.children.length) {
    const li = document.createElement('li');
    li.textContent = 'Keine offenen Reviews.';
    ul.appendChild(li);
  }
}

function wireButtons() {
  const quelle = () => document.getElementById('quelle').value;
  document.getElementById('btn-sync').onclick = async () => {
    setStatus('Sync ' + quelle() + ' läuft ...');
    const r = await invoke('sync_run', { source: quelle() });
    setStatus('Sync ' + quelle() + ': ' + JSON.stringify(r.sync) + ' Merge: ' + JSON.stringify(r.merge));
    await laden();
  };
  document.getElementById('btn-sync-ext').onclick = async () => {
    setStatus('Erweiterter Sync (90 Tage) ' + quelle() + ' läuft ...');
    const r = await invoke('sync_extended', { source: quelle() });
    setStatus('Erweitert: ' + JSON.stringify(r));
    await laden();
  };
  document.getElementById('btn-merge').onclick = async () => {
    const r = await invoke('merge_run');
    setStatus('Vereinigung: ' + JSON.stringify(r));
    await laden();
  };
  document.getElementById('btn-insights').onclick = async () => {
    await loadInsights();
    setStatus('Insights aktualisiert.');
  };
  document.getElementById('btn-digest').onclick = async () => {
    const text = await invoke('digest_render');
    setStatus('Digest:\n' + text);
  };
  document.getElementById('btn-scheduler-start').onclick = async () => {
    const ok = await invoke('scheduler_start');
    setStatus(ok ? 'Scheduler gestartet (täglich 30d + Insights, wöchentlich 90d + Digest).' : 'Scheduler lief bereits.');
  };
  document.getElementById('btn-scheduler-stop').onclick = async () => {
    const ok = await invoke('scheduler_stop');
    setStatus(ok ? 'Scheduler gestoppt.' : 'Scheduler lief nicht.');
  };
  document.getElementById('chat-form').onsubmit = async (ev) => {
    ev.preventDefault();
    const input = document.getElementById('chat-input');
    const text = input.value.trim();
    if (!text) return;
    input.value = '';
    const log = document.getElementById('chat-log');
    const p = document.createElement('p');
    p.textContent = 'Du: ' + text;
    log.appendChild(p);
    const antwort = await invoke('chat_ask', { input: text });
    const p2 = document.createElement('p');
    p2.textContent = 'Sportpult: ' + antwort;
    log.appendChild(p2);
    log.scrollTop = log.scrollHeight;
  };
}

window.addEventListener('DOMContentLoaded', async () => {
  wireButtons();
  wireZielForm();
  await laden();
});

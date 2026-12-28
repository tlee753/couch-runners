// Shared by the TV view and the player view.

// Theme: dark by default, remembered per device. The <head> of each page applies it before paint.
function themeIcon() {
  return document.documentElement.dataset.theme === 'light' ? '🌙' : '☀️';
}
function toggleTheme() {
  const t = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
  document.documentElement.dataset.theme = t;
  localStorage.setItem('couchrunners-theme', t);
}

function connect(token, onState, onError) {
  const proto = location.protocol === 'https:' ? 'wss' : 'ws';
  const url = `${proto}://${location.host}/ws` + (token ? `?token=${encodeURIComponent(token)}` : '');
  let ws;
  const open = () => {
    ws = new WebSocket(url);
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (m.type === 'state') {
        onState(m);
      } else if (m.type === 'error') onError(m.message);
    };
    ws.onclose = () => setTimeout(open, 1000);
  };
  open();
  return {
    send(msg) {
      if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
      else onError('Reconnecting… try again in a second');
    },
  };
}

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

/**
 * Update an element's HTML, touching only the top-level children that changed.
 * Untouched parts keep their typing and focus, and don't replay their
 * entrance animations (so a vote coming in doesn't flash the whole screen).
 */
function setHtml(el, html) {
  if (el._html === html) return;
  const parse = (h) => { const t = document.createElement('template'); t.innerHTML = h; return [...t.content.childNodes]; };
  const before = el._html == null ? null : parse(el._html);
  el._html = html;
  const after = parse(html);
  const cur = [...el.childNodes];
  // Compare with what was rendered last time, not the live DOM, which scripts may have changed.
  if (!before || before.length !== after.length || cur.length !== after.length) {
    el.replaceChildren(...after);
    return;
  }
  after.forEach((n, i) => { if (!before[i].isEqualNode(n)) el.replaceChild(n, cur[i]); });
}

function avatar(p, size = '') {
  const initial = esc([...p.name][0] || '?').toUpperCase();
  return `<span class="avatar ${size}" style="--c:${p.color}">${initial}</span>`;
}

function chip(p) {
  return `<span class="chip">${avatar(p, 'sm')}${esc(p.name)}</span>`;
}

function fmt(n) {
  return n.toLocaleString('en-US');
}

function plural(n, word) {
  return `${n} ${word}${n === 1 ? '' : 's'}`;
}

/** A racer's card: a button when `attrs` says so. */
function racerCard(st, kind, { tag = 'div', attrs = '', cls = '', extra = '' } = {}) {
  const c = st.cast[kind];
  return `<${tag} class="racer ${cls}" ${attrs}><span class="emoji">${c.emoji}</span><b>${esc(c.name)}${extra}</b><span class="power">${esc(c.power)}</span></${tag}>`;
}

function dieHtml(n) {
  return `<span class="die">${n || '✕'}</span>`;
}

/** An event's text, then who it moved from where to where. */
function eventHtml(st, e) {
  const at = (n) => (n === 0 ? 'GO' : n === st.track.finish ? '🏁' : n);
  return `<span>${esc(e.text)}</span>${e.moves.map(([i, from, to]) => `<span class="move ${to < from ? 'back' : ''}">
    <span class="emoji">${st.cast[st.race.racers[i].kind].emoji}</span> ${at(from)} → ${at(to)}</span>`).join('')}`;
}

function ordinal(n) {
  return n + (['th', 'st', 'nd', 'rd'][n] || 'th');
}

/** Players sorted best first; race wins break ties. */
function standings(players) {
  const list = players.map((p, i) => ({ ...p, i })).sort((a, b) => b.score - a.score || b.wins - a.wins);
  list.forEach((p, k) => {
    const q = list[k - 1];
    p.rank = q && q.score === p.score && q.wins === p.wins ? q.rank : k + 1;
  });
  return list;
}

function boardHtml(st, me = null) {
  const over = st.phase.kind === 'game_over';
  return `<div class="board">${standings(st.players).map((p) => {
    const r = st.race && st.race.racers.find((x) => x.owner === p.i);
    const gain = st.race && st.race.awarded[p.i] ? `+${st.race.awarded[p.i]}` : '';
    return `<div class="row ${p.i === me || (me == null && over && p.rank === 1) ? 'first' : ''}"><span>${p.rank}</span>${avatar(p, 'sm')}
      <span class="emoji">${r ? st.cast[r.kind].emoji : ''}</span><span class="name">${esc(p.name)}</span>
      <span class="gain">${gain}</span><span class="score">${p.score}</span></div>`;
  }).join('')}</div>`;
}

function winnerText(st) {
  const top = standings(st.players).filter((p) => p.rank === 1);
  return top.length > 1 ? `🏆 A tie: ${top.map((p) => esc(p.name)).join(' & ')}!` : `🏆 ${esc(top[0].name)} wins!`;
}

function toast(msg) {
  let el = document.getElementById('toast');
  if (!el) {
    el = document.createElement('div');
    el.id = 'toast';
    document.body.appendChild(el);
  }
  el.textContent = msg;
  el.classList.add('show');
  clearTimeout(el._t);
  el._t = setTimeout(() => el.classList.remove('show'), 2800);
}

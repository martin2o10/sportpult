// Zeichen fuer Sportarten und Menue, als Linien in einem 24er-Raster. Sie
// uebernehmen die Schriftfarbe und stehen immer neben einem Text.

const SYMBOLE = {
  running: '<circle cx="15" cy="4.4" r="1.9"/><path d="M6.5 11l3-3.5 4.5 1-2.6 5.2 3.4 2.6-.6 4.7M10.6 14.5L9 18H4.8M14 8.5l2 3h3"/>',
  cycling: '<circle cx="5.8" cy="16.5" r="3.6"/><circle cx="18.2" cy="16.5" r="3.6"/><path d="M5.8 16.5l3.4-6.2h6.3l2.7 6.2M9.2 10.3l3 6.2 3.3-6.2-1-3.3h2.3M7.6 7.8h3"/>',
  rowing: '<circle cx="9.5" cy="5.2" r="1.9"/><path d="M8.7 8.6l1 5.4h5.6M9.2 10.2l5 1.2M11.8 8.4l8.4 8M2.5 16.4h19c-1.6 3-4.6 3.8-9.5 3.8s-7.9-.8-9.5-3.8z"/>',
  strength: '<path d="M8 12h8M5.6 8v8M8 6.2v11.6M16 6.2v11.6M18.4 8v8M3 10.6v2.8M21 10.6v2.8"/>',
  yoga: '<circle cx="12" cy="4.6" r="1.9"/><path d="M12 8v5.6M12 8.8c-2 1.4-3.6 3-5.4 5M12 8.8c2 1.4 3.6 3 5.4 5M12 13.6c-3 .6-5 2.2-8 4.4 2.6 2 5.4 1 8-.6 2.6 1.6 5.4 2.6 8 .6-3-2.2-5-3.8-8-4.4z"/>',
  sup: '<circle cx="10" cy="4.4" r="1.9"/><path d="M9.8 7.8v5.4l2 4.3M9.8 13.2L8 17.5M9.8 8.8l5.6 2.6M17 3.4l-2.8 13.8M3 18c4.6 2.6 13.4 2.6 18 0"/>',
  swimming: '<circle cx="17.4" cy="8.6" r="1.9"/><path d="M4.4 13.4l6-4.8 4.4 4.4M10.4 8.6l3.2-2.8M2.5 17.4c1.6 1.4 3.2 1.4 4.8 0 1.6 1.4 3.2 1.4 4.7 0 1.6 1.4 3.2 1.4 4.8 0 1.5 1.4 3.1 1.4 4.7 0"/>',
  hiking: '<path d="M2.5 19l7-12 4.4 7.4 2-3L21.5 19zM7.6 10.4l1.9 1.6 1.9-1.6"/>',
  walking: '<circle cx="12.6" cy="4.4" r="1.9"/><path d="M12 8l-.8 6 3 3 .6 4M11.2 14l-1.4 3.6L7.6 21M12 8.4l-3.6 2-.6 3.2M12.4 9.2l2 3 2.8.6"/>',
  other: '<circle cx="12" cy="12" r="8"/><path d="M12 7.6V12l3 2"/>',

  uebersicht: '<path d="M3.5 11L12 4l8.5 7M6 9.4V20h12V9.4M10 20v-5.6h4V20"/>',
  kalender: '<rect x="3.5" y="5" width="17" height="15.5" rx="2"/><path d="M3.5 9.8h17M8 3v4M16 3v4M8 14h3M13.5 14h2.5M8 17.2h3"/>',
  aktivitaeten: '<path d="M8.5 6h12M8.5 12h12M8.5 18h12M4 6h.6M4 12h.6M4 18h.6"/>',
  analyse: '<path d="M3.5 3.5v17h17M7 15.5l4-5 3.4 3L20 7"/>',
  gesundheit: '<path d="M12 20.200C6.500 16.300 3.500 13 3.500 9.300A4.600 4.600 0 0 1 12 6.900a4.600 4.600 0 0 1 8.500 2.400c0 3.700-3 7-8.500 10.900zM7 11.600h2.600l1.500-2.800 2 5 1.400-2.200H17"/>',
  bestleistungen: '<path d="M7.5 4h9v5.5a4.5 4.5 0 0 1-9 0zM7.5 5.6H4c0 3 1.2 4.8 3.8 5M16.5 5.6H20c0 3-1.2 4.8-3.8 5M12 14v3.6M8.4 20.4c.4-2 1.6-2.8 3.6-2.8s3.2.8 3.6 2.8z"/>',
  plan: '<rect x="5" y="4.5" width="14" height="16" rx="2"/><path d="M9 3h6v3H9zM8.4 11l1.2 1.2 2-2.4M14 11h2M8.4 16l1.2 1.2 2-2.4M14 16h2"/>',
  ziele: '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4.6"/><circle cx="12" cy="12" r=".8"/>',
  teilen: '<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M4 17l5-5.4 3.6 3.6 2.6-2.4 5 4.4"/><circle cx="15.6" cy="8.8" r="1.4"/>',
  lexikon: '<path d="M12 6.4C10 4.8 7.4 4.4 3.8 4.6v13.6c3.6-.2 6.2.2 8.2 1.8 2-1.6 4.6-2 8.2-1.8V4.6C16.600 4.4 14 4.800 12 6.400zM12 6.400V20"/>',
  einstellungen: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  verbindungen: '<path d="M10 14l4-4M8.600 11.400l-2.800 2.800a3.500 3.500 0 0 0 5 5l2.800-2.800M15.400 12.600l2.800-2.800a3.500 3.500 0 0 0-5-5l-2.800 2.800"/>',
  haken: '<path d="M5 12.500l4.600 4.600L19 7.400"/>',
  hoch: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  runter: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  gleich: '<path d="M5 12h14M13 6l6 6-6 6"/>',
  achtung: '<path d="M12 4L2.800 20h18.400zM12 10v4.600M12 17.200v.1"/>',
  neutral: '<circle cx="12" cy="12" r="8.500"/><path d="M12 11v5.400M12 7.800v.1"/>',
  benutzer: '<circle cx="12" cy="8" r="3.600"/><path d="M4.800 20c.6-4 3.400-6 7.200-6s6.600 2 7.200 6"/>',
  flagge: '<path d="M6 21V4M6 4.600c4-2 7 2 12 0v8.800c-5 2-8-2-12 0"/>',
};

function symbol(name, klasse = '') {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  s.setAttribute('viewBox', '0 0 24 24');
  s.setAttribute('class', `symbol ${klasse}`.trim());
  s.setAttribute('aria-hidden', 'true');
  // Fester Inhalt aus der Tabelle oben, nie Daten.
  s.innerHTML = SYMBOLE[name] || SYMBOLE.other;
  return s;
}

/// Rundes Zeichen in der Farbe der Sportart.
function sportzeichen(sport) {
  const f = el('span', { className: `zeichen z-${farbgruppe(sport)}` });
  f.append(symbol(sport in SYMBOLE ? sport : 'other'));
  return f;
}

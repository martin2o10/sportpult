// Sportpult Frontend, schlank und ohne Build-Schritt.
async function init() {
  const status = document.getElementById('db-status');
  try {
    const path = await window.__TAURI__.core.invoke('db_init');
    status.textContent = 'Datenbank bereit: ' + path;
  } catch (err) {
    status.textContent = 'Fehler beim Initialisieren der Datenbank: ' + err;
  }
}

window.addEventListener('DOMContentLoaded', init);

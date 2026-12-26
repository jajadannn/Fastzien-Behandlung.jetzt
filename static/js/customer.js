// ===== Customer Portal JS =====

const connectionError = 'Verbindungsfehler. Bitte versuche es erneut.';

// Shows a result on the page that opens after a change.
function finishWith(message) {
  sessionStorage.setItem('portal-message', message);
  window.location.reload();
}
(function() {
  const message = sessionStorage.getItem('portal-message');
  const box = document.getElementById('success-msg');
  if (!message || !box) return;
  sessionStorage.removeItem('portal-message');
  window.addEventListener('load', () => { box.textContent = message; box.style.display = 'block'; });
})();

document.querySelectorAll('.portal-dialog').forEach(dialog => {
  dialog.querySelectorAll('[data-close]').forEach(button => button.addEventListener('click', () => dialog.close()));
});

function showDialogError(id, message) {
  const box = document.getElementById(id);
  box.textContent = message || '';
  box.style.display = message ? 'block' : 'none';
}

let cancelId;
function cancelAppointment(id, when) {
  cancelId = id;
  document.getElementById('cancel-when').textContent = when;
  showDialogError('cancel-error');
  document.getElementById('cancel-dialog').showModal();
}
document.getElementById('cancel-confirm')?.addEventListener('click', async event => {
  const button = event.currentTarget;
  button.disabled = true;
  try {
    const res = await fetch('/api/appointments/' + cancelId + '/cancel', { method: 'POST' });
    const data = await res.json();
    if (data.success) return finishWith('Dein Termin am ' + document.getElementById('cancel-when').textContent + ' ist storniert. Du bekommst eine Bestätigung per E-Mail.');
    showDialogError('cancel-error', data.error || 'Die Stornierung hat nicht geklappt.');
  } catch (err) {
    showDialogError('cancel-error', connectionError);
  }
  button.disabled = false;
});

// ===== Reschedule: only offers times that are free =====
(function() {
  const dialog = document.getElementById('reschedule-dialog');
  if (!dialog) return;
  const date = document.getElementById('reschedule-date');
  const slots = document.getElementById('reschedule-slots');
  const confirm = document.getElementById('reschedule-confirm');
  let id, time, version = 0;

  window.openReschedule = function(appointment, when) {
    id = appointment; time = null; version++;
    document.getElementById('reschedule-when').textContent = when;
    date.value = ''; confirm.disabled = true;
    slots.textContent = 'Wähle zuerst ein Datum.';
    showDialogError('reschedule-msg');
    dialog.showModal();
  };

  date.addEventListener('change', async () => {
    const request = ++version;
    time = null; confirm.disabled = true;
    showDialogError('reschedule-msg');
    if (!date.value) { slots.textContent = 'Wähle zuerst ein Datum.'; return; }
    slots.textContent = 'Freie Termine werden geladen …';
    try {
      const res = await fetch('/api/appointments/available-slots?date=' + date.value + '&_=' + Date.now());
      const data = await res.json();
      if (request !== version) return;
      if (!res.ok) throw new Error();
      if (!data.slots.length) { slots.textContent = 'An diesem Tag ist nichts frei. Probiere einen anderen.'; return; }
      slots.textContent = '';
      data.slots.forEach(slot => {
        const button = document.createElement('button');
        button.type = 'button'; button.className = 'slot-btn'; button.textContent = slot.display;
        button.setAttribute('aria-pressed', 'false');
        button.addEventListener('click', () => {
          slots.querySelectorAll('.slot-btn').forEach(other => { other.classList.toggle('selected', other === button); other.setAttribute('aria-pressed', String(other === button)); });
          time = slot.time; confirm.disabled = false;
        });
        slots.appendChild(button);
      });
    } catch (err) {
      if (request === version) slots.textContent = 'Die freien Termine lassen sich gerade nicht laden. Bitte versuche es später erneut oder melde dich in der Praxis.';
    }
  });

  confirm.addEventListener('click', async () => {
    if (!time) return;
    confirm.disabled = true;
    try {
      const res = await fetch('/api/appointments/' + id + '/reschedule', {
        method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({ date: date.value, time }),
      });
      const data = await res.json();
      if (data.success) return finishWith('Dein Termin ist verschoben auf ' + date.value.split('-').reverse().join('.') + ' um ' + time + ' Uhr. Du bekommst eine Bestätigung per E-Mail.');
      showDialogError('reschedule-msg', data.error || 'Das Verschieben hat nicht geklappt.');
    } catch (err) {
      showDialogError('reschedule-msg', connectionError);
    }
    confirm.disabled = false;
  });
})();

// ===== Date fields: tomorrow at the earliest, in Berlin time =====
document.querySelectorAll('input[type="date"][data-from-tomorrow]').forEach(input => {
  const day = offset => new Intl.DateTimeFormat('sv-SE', {timeZone:'Europe/Berlin',year:'numeric',month:'2-digit',day:'2-digit'}).format(new Date(Date.now() + offset * 86400000));
  input.min = day(1); input.max = day(180);
});

// ===== Waiting list =====
document.getElementById('waitlist-form')?.addEventListener('submit', async event => {
  event.preventDefault();
  const date = document.getElementById('waitlist-date').value;
  const box = document.getElementById('waitlist-msg');
  const show = (text, ok) => { box.className = ok ? 'portal-success' : 'portal-error'; box.textContent = text; box.style.display = 'block'; };
  try {
    const res = await fetch('/api/appointments/waitlist/add', {
      method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({ date }),
    });
    const data = await res.json();
    if (data.success) show('Du stehst für den ' + date.split('-').reverse().join('.') + ' auf der Warteliste. Wird etwas frei, bekommst du eine E-Mail.', true);
    else show(data.error || 'Der Eintrag hat nicht geklappt.', false);
  } catch (err) { show(connectionError, false); }
});

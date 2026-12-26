// ===== Admin Dashboard JS =====

async function logout() {
  await fetch('/api/auth/logout', { method: 'POST' });
  window.location.href = '/';
}

async function markPaid(paymentId) {
  try {
    const res = await fetch('/api/admin/payments/' + paymentId + '/mark-paid', { method: 'POST' });
    const data = await res.json();
    if (data.success) {
      window.location.href = window.location.pathname + '?t=' + Date.now();
    } else {
      alert(data.error || 'Fehler');
    }
  } catch (err) {
    alert('Verbindungsfehler');
  }
}

function showCancelError(message) {
  const box = document.getElementById('cancel-error');
  box.textContent = message || '';
  box.style.display = message ? 'block' : 'none';
}

function openCancelModal(id, name, when) {
  document.getElementById('cancel-appointment-id').value = id;
  document.getElementById('cancel-who').textContent = name;
  document.getElementById('cancel-when').textContent = when;
  document.getElementById('cancel-suggest-1').value = '';
  document.getElementById('cancel-suggest-2').value = '';
  showCancelError();
  document.getElementById('cancel-modal-overlay').classList.add('active');
}

function closeCancelModal() {
  document.getElementById('cancel-modal-overlay').classList.remove('active');
}

async function confirmCancelWithSuggestions() {
  const id = document.getElementById('cancel-appointment-id').value;
  // The server reads the plain date-time value of the fields and formats it for the e-mail.
  const slots = ['cancel-suggest-1', 'cancel-suggest-2'].map(field => document.getElementById(field).value).filter(Boolean);
  showCancelError();

  const btn = document.getElementById('btn-cancel-confirm');
  btn.querySelector('.btn-text').style.display = 'none';
  btn.querySelector('.btn-loader').style.display = 'inline-block';
  btn.disabled = true;

  try {
    const res = await fetch('/api/admin/appointments/cancel-suggest', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ appointment_id: parseInt(id), slots: slots }),
    });
    const data = await res.json();
    if (data.success) {
      window.location.href = window.location.pathname + '?t=' + Date.now();
    } else {
      showCancelError(data.error || 'Der Termin konnte nicht storniert werden.');
    }
  } catch (err) {
    showCancelError('Verbindungsfehler. Bitte versuche es erneut.');
  } finally {
    btn.querySelector('.btn-text').style.display = 'inline';
    btn.querySelector('.btn-loader').style.display = 'none';
    btn.disabled = false;
  }
}

function addSuggestSlot() {
  const container = document.getElementById('suggest-slots');
  const row = document.createElement('div');
  row.className = 'suggest-slot-row';
  row.innerHTML = '<input type="datetime-local" class="suggest-input" aria-label="Weiterer Terminvorschlag"><button type="button" onclick="this.parentElement.remove()" class="btn-small btn-danger" aria-label="Vorschlag entfernen">✕</button>';
  container.appendChild(row);
}

async function sendSuggestion(customerId) {
  const slots = Array.from(document.querySelectorAll('.suggest-input')).map(input => input.value).filter(Boolean);

  if (slots.length === 0) {
    alert('Bitte mindestens einen Termin auswählen');
    return;
  }

  try {
    const res = await fetch('/api/admin/appointments/suggest', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ customer_id: customerId, slots: slots }),
    });
    const data = await res.json();
    if (data.success) {
      document.querySelectorAll('.suggest-input').forEach(input => { input.value = ''; });
      alert('Terminvorschläge per E-Mail gesendet!');
    } else {
      alert(data.error || 'Fehler');
    }
  } catch (err) {
    alert('Verbindungsfehler');
  }
}

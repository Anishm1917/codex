// SaveWalterWhite.com — front-end interactivity
// Note: this is a tribute/demo site. No real payments are processed.

(function () {
  "use strict";

  var GOAL = 737000; // Walt's famous number
  var STORAGE_KEY = "saveWalterWhite.raised";

  var amountInput = document.getElementById("amount");
  var amountButtons = document.querySelectorAll(".amount-btn");
  var form = document.getElementById("donateForm");
  var nameInput = document.getElementById("name");
  var messageInput = document.getElementById("message");
  var messagesList = document.getElementById("messagesList");
  var progressBar = document.getElementById("progressBar");
  var raisedEl = document.getElementById("raisedAmount");
  var goalEl = document.getElementById("goalAmount");

  function formatMoney(value) {
    return "$" + Math.round(value).toLocaleString("en-US");
  }

  function loadRaised() {
    var stored = parseFloat(localStorage.getItem(STORAGE_KEY));
    return isNaN(stored) ? 12450 : stored; // seed with a starting amount
  }

  function saveRaised(value) {
    try {
      localStorage.setItem(STORAGE_KEY, String(value));
    } catch (e) {
      /* storage may be unavailable; ignore */
    }
  }

  function renderProgress(raised) {
    var pct = Math.min(100, (raised / GOAL) * 100);
    progressBar.style.width = pct.toFixed(2) + "%";
    raisedEl.textContent = formatMoney(raised);
    goalEl.textContent = formatMoney(GOAL);
  }

  // Amount preset buttons
  amountButtons.forEach(function (btn) {
    btn.addEventListener("click", function () {
      amountButtons.forEach(function (b) {
        b.classList.remove("selected");
      });
      btn.classList.add("selected");
      amountInput.value = btn.getAttribute("data-amount");
    });
  });

  // Clear preset highlight when typing a custom amount
  amountInput.addEventListener("input", function () {
    amountButtons.forEach(function (b) {
      b.classList.remove("selected");
    });
  });

  function showToast(text) {
    var toast = document.createElement("div");
    toast.className = "toast";
    toast.textContent = text;
    document.body.appendChild(toast);
    // force reflow so the transition runs
    void toast.offsetWidth;
    toast.classList.add("show");
    setTimeout(function () {
      toast.classList.remove("show");
      setTimeout(function () {
        toast.remove();
      }, 450);
    }, 4000);
  }

  function escapeHtml(str) {
    var div = document.createElement("div");
    div.textContent = str;
    return div.innerHTML;
  }

  function addMessage(name, text) {
    var li = document.createElement("li");
    var who = document.createElement("strong");
    who.textContent = name || "Anonymous";
    var what = document.createElement("span");
    what.textContent = text;
    li.appendChild(who);
    li.appendChild(what);
    messagesList.insertBefore(li, messagesList.firstChild);
  }

  form.addEventListener("submit", function (e) {
    e.preventDefault();

    var amount = parseFloat(amountInput.value);
    if (isNaN(amount) || amount < 1) {
      showToast("Please enter a donation amount of at least $1.");
      amountInput.focus();
      return;
    }

    var donor = nameInput.value.trim();
    var note = messageInput.value.trim();

    var raised = loadRaised() + amount;
    saveRaised(raised);
    renderProgress(raised);

    if (note) {
      addMessage(donor || "A kind stranger", note);
    }

    showToast(
      "Thank you" +
        (donor ? ", " + donor : "") +
        "! Your gift of " +
        formatMoney(amount) +
        " brings Walter closer to the treatment he needs. ❤"
    );

    form.reset();
    amountButtons.forEach(function (b) {
      b.classList.remove("selected");
    });
  });

  // Initial render
  renderProgress(loadRaised());
})();

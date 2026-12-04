/* Top view of the G502 X PLUS as a vector illustration (own drawing, modelled on
   the real proportions: angular shell, split main buttons, metal wheel, thumb
   buttons, textured grips and the 8-LED LIGHTSYNC strip at the rear of the shell).
   Button indices match the onboard profile's assignment table. */
(function (global) {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';

  var BODY = 'M78 30 C100 12 130 6 165 4 C200 4 228 14 246 40 C264 70 276 120 280 190 C284 250 284 310 274 360 C264 410 236 448 196 458 C164 466 128 462 104 446 C88 436 80 422 72 410 C52 392 30 372 20 346 C10 318 12 290 24 268 C32 254 40 246 42 234 C44 200 44 160 48 128 C54 90 64 56 78 30 Z';
  // LIGHTSYNC strip: two cubic segments from the thumb rest round to the right flank.
  var STRIP = [[78, 330], [104, 352], [150, 364], [196, 360], [226, 357], [244, 346], [256, 318]];
  var STRIP_D = 'M78 330 C104 352 150 364 196 360 C226 357 244 346 256 318';
  var LEDS = 8;

  // index -> label key, hint, shape markup, marker position
  var BUTTONS = [
    { i: 0, key: 'btn.left', hint: 'G1', dot: [110, 150] },
    { i: 1, key: 'btn.right', hint: 'G2', dot: [234, 132] },
    { i: 2, key: 'btn.middle', hint: 'G3', dot: [172, 108] },
    { i: 12, key: 'btn.scrollup', hint: '', dot: [172, 58] },
    { i: 11, key: 'btn.scrolldown', hint: '', dot: [172, 157] },
    { i: 6, key: 'btn.tiltleft', hint: '', dot: [147, 108] },
    { i: 7, key: 'btn.tiltright', hint: '', dot: [197, 108] },
    { i: 8, key: 'btn.profile', hint: 'G9', dot: [172, 211] },
    { i: 9, key: 'btn.dpiup', hint: 'G8', dot: [80, 90] },
    { i: 10, key: 'btn.dpidown', hint: 'G7', dot: [74, 128] },
    { i: 4, key: 'btn.sniper', hint: 'G6', dot: [56, 125] },
    { i: 5, key: 'btn.forward', hint: 'G5', dot: [46, 166] },
    { i: 3, key: 'btn.back', hint: 'G4', dot: [44, 210] }
  ];
  var ORDER = [0, 1, 2, 12, 11, 6, 7, 3, 5, 4, 10, 9, 8];

  var SHAPES = {
    0: '<path class="m-part m-btn" data-index="0" clip-path="url(#lm-clip)" d="M20 0 H171 V40 C160 44 150 50 147 58 L149 240 C118 246 70 254 20 262 Z"/>',
    1: '<path class="m-part m-btn" data-index="1" clip-path="url(#lm-clip)" d="M171 0 H300 V185 C268 202 232 226 197 240 L195 58 C192 50 182 44 171 40 Z"/>',
    2: '<rect class="m-part m-wheel" data-index="2" x="160" y="72" width="24" height="74" rx="9"/>',
    8: '<rect class="m-part m-small" data-index="8" x="162" y="197" width="20" height="29" rx="6"/>',
    9: '<rect class="m-part m-small" data-index="9" x="74" y="74" width="12" height="32" rx="5" transform="rotate(-10 80 90)"/>',
    10: '<rect class="m-part m-small" data-index="10" x="68" y="112" width="12" height="32" rx="5" transform="rotate(-6 74 128)"/>',
    4: '<rect class="m-part m-side" data-index="4" x="50" y="110" width="13" height="30" rx="6" transform="rotate(-14 56 125)"/>',
    5: '<rect class="m-part m-side" data-index="5" x="40" y="146" width="13" height="40" rx="6" transform="rotate(-4 46 166)"/>',
    3: '<rect class="m-part m-side" data-index="3" x="38" y="190" width="13" height="40" rx="6" transform="rotate(-2 44 210)"/>',
    12: '<circle class="m-part m-hit" data-index="12" cx="172" cy="58" r="9"/>',
    11: '<circle class="m-part m-hit" data-index="11" cx="172" cy="157" r="8"/>',
    6: '<circle class="m-part m-hit" data-index="6" cx="147" cy="108" r="9"/>',
    7: '<circle class="m-part m-hit" data-index="7" cx="197" cy="108" r="9"/>'
  };

  var ribs = '';
  for (var y = 75; y < 146; y += 4) ribs += '<path d="M160 ' + y + 'h24"/>';

  var MARKUP =
    '<defs>' +
      '<clipPath id="lm-clip"><path d="' + BODY + '"/></clipPath>' +
      '<linearGradient id="lm-palm" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2c2f34"/><stop offset="1" stop-color="#16181b"/></linearGradient>' +
      '<linearGradient id="lm-shell" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#3a3e45"/><stop offset="0.55" stop-color="#25282d"/><stop offset="1" stop-color="#1b1d21"/></linearGradient>' +
      '<linearGradient id="lm-btn" x1="0" y1="0" x2="0.6" y2="1"><stop offset="0" stop-color="#454a52"/><stop offset="1" stop-color="#26292e"/></linearGradient>' +
      '<linearGradient id="lm-wheel" x1="0" x2="1"><stop offset="0" stop-color="#2b2e33"/><stop offset="0.5" stop-color="#9aa1aa"/><stop offset="1" stop-color="#2b2e33"/></linearGradient>' +
      '<linearGradient id="lm-side" x1="0" x2="1"><stop offset="0" stop-color="#1e2024"/><stop offset="1" stop-color="#4a4f57"/></linearGradient>' +
      '<radialGradient id="lm-hl" cx="0.38" cy="0.22" r="0.55"><stop offset="0" stop-color="#fff" stop-opacity="0.13"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>' +
      '<pattern id="lm-grip" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(38)"><rect width="5" height="5" fill="#17191c"/><path d="M0 0v5" stroke="#2d3036" stroke-width="2"/></pattern>' +
      '<filter id="lm-shadow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="10"/></filter>' +
      '<filter id="lm-glow" x="-200%" y="-200%" width="500%" height="500%"><feGaussianBlur stdDeviation="6"/></filter>' +
    '</defs>' +
    '<ellipse class="m-shadow" cx="152" cy="246" rx="122" ry="214" filter="url(#lm-shadow)"/>' +
    '<path class="m-body" d="' + BODY + '"/>' +
    '<g clip-path="url(#lm-clip)">' +
      '<path fill="url(#lm-grip)" d="M262 140 C278 200 284 270 276 336 L300 336 L300 140 Z"/>' +
      '<path fill="url(#lm-grip)" d="M8 280 C18 334 46 380 82 408 L70 430 L0 430 L0 280 Z"/>' +
      '<path class="m-shell" d="M0 0 H300 V300 L256 318 C244 346 226 357 196 360 C150 364 104 352 78 330 C64 300 50 270 42 240 L0 240 Z"/>' +
      '<path class="m-facet" d="M66 298 C104 290 146 278 172 262 C200 276 236 288 268 290"/>' +
      '<path class="m-facet" d="M120 420 C150 432 190 430 222 414"/>' +
      '<ellipse cx="128" cy="130" rx="92" ry="150" fill="url(#lm-hl)"/>' +
    '</g>' +
    '<path class="m-seam" d="M78 330 C64 300 50 270 42 240"/>' +
    SHAPES[0] + SHAPES[1] +
    '<path class="m-spine" d="M147 58 C150 50 160 44 171 42 C182 44 192 50 195 58 L197 240 L172 262 L149 240 Z"/>' +
    '<rect class="m-slot" x="155" y="65" width="34" height="88" rx="11"/>' +
    SHAPES[2] +
    '<g class="m-ribs">' + ribs + '</g>' +
    '<rect class="m-mode" x="162" y="166" width="20" height="23" rx="6"/>' +
    '<circle class="m-mode-icon" cx="172" cy="177.5" r="4.2"/>' +
    SHAPES[8] + SHAPES[9] + SHAPES[10] + SHAPES[4] + SHAPES[5] + SHAPES[3] +
    '<path class="m-strip-groove" d="' + STRIP_D + '"/>' +
    '<g class="m-light"><g class="m-glows"></g><g class="m-leds"></g></g>' +
    SHAPES[12] + SHAPES[11] + SHAPES[6] + SHAPES[7] +
    '<g class="m-dots"></g>';

  // Evenly spaced points (by arc length) along the strip, with their tangent angle.
  function ledPositions() {
    function bez(p0, p1, p2, p3, t) {
      var u = 1 - t;
      return [u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
              u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1]];
    }
    var pts = [];
    for (var s = 0; s < 2; s++) {
      var a = STRIP[s * 3], b = STRIP[s * 3 + 1], c = STRIP[s * 3 + 2], d = STRIP[s * 3 + 3];
      for (var k = 0; k <= 100; k++) { if (s && !k) continue; pts.push(bez(a, b, c, d, k / 100)); }
    }
    var len = [0];
    for (var i = 1; i < pts.length; i++) len.push(len[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
    var total = len[len.length - 1], out = [];
    for (var n = 0; n < LEDS; n++) {
      var target = total * (n + 0.5) / LEDS, j = 1;
      while (len[j] < target) j++;
      var p = pts[j], q = pts[j - 1];
      out.push({ x: p[0], y: p[1], a: Math.atan2(p[1] - q[1], p[0] - q[0]) * 180 / Math.PI });
    }
    return out;
  }
  var POSITIONS = ledPositions();

  function build(opts) {
    opts = opts || {};
    var svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 -6 300 476');
    svg.setAttribute('class', 'mouse-svg' + (opts.interactive ? ' interactive' : ''));
    svg.setAttribute('role', opts.interactive ? 'group' : 'img');
    svg.innerHTML = MARKUP; // static drawing, no user or translated text

    var leds = [], glows = [];
    var ledGroup = svg.querySelector('.m-leds'), glowGroup = svg.querySelector('.m-glows');
    POSITIONS.forEach(function (p, n) {
      var g = document.createElementNS(NS, 'circle');
      g.setAttribute('cx', p.x); g.setAttribute('cy', p.y); g.setAttribute('r', '9');
      g.setAttribute('filter', 'url(#lm-glow)');
      g.setAttribute('class', 'm-led-glow');
      g.style.setProperty('--n', n);
      glowGroup.appendChild(g);
      var r = document.createElementNS(NS, 'rect');
      r.setAttribute('x', p.x - 10.5); r.setAttribute('y', p.y - 3); r.setAttribute('width', '21'); r.setAttribute('height', '6'); r.setAttribute('rx', '3');
      r.setAttribute('transform', 'rotate(' + p.a.toFixed(1) + ' ' + p.x.toFixed(1) + ' ' + p.y.toFixed(1) + ')');
      r.setAttribute('class', 'm-led');
      r.style.setProperty('--n', n);
      ledGroup.appendChild(r);
      leds.push(r); glows.push(g);
    });

    var parts = {}, dots = {};
    var dotGroup = svg.querySelector('.m-dots');
    BUTTONS.forEach(function (b) {
      var shape = svg.querySelector('.m-part[data-index="' + b.i + '"]');
      parts[b.i] = shape;
      var dot = document.createElementNS(NS, 'circle');
      dot.setAttribute('cx', b.dot[0]); dot.setAttribute('cy', b.dot[1]); dot.setAttribute('r', '3.4');
      dot.setAttribute('class', 'm-dot');
      dotGroup.appendChild(dot);
      dots[b.i] = dot;
      if (!opts.interactive) { shape.style.pointerEvents = 'none'; dot.style.display = 'none'; return; }
      shape.setAttribute('role', 'button');
      shape.addEventListener('click', function () { opts.onPick && opts.onPick(b.i); });
      shape.addEventListener('mouseenter', function () { dot.classList.add('hover'); opts.onHover && opts.onHover(b.i, true); });
      shape.addEventListener('mouseleave', function () { dot.classList.remove('hover'); opts.onHover && opts.onHover(b.i, false); });
    });
    var light = svg.querySelector('.m-light');

    return {
      svg: svg,
      parts: parts,
      setActive: function (index) {
        Object.keys(parts).forEach(function (k) {
          var on = Number(k) === index;
          parts[k].classList.toggle('active', on);
          dots[k].classList.toggle('active', on);
        });
      },
      setLabels: function (fn) {
        BUTTONS.forEach(function (b) { parts[b.i].setAttribute('aria-label', fn(b)); });
      },
      setLight: function (L) {
        var mode = L ? L.effect : 'off';
        svg.classList.remove('light-off', 'light-static', 'light-breathe', 'light-cycle', 'light-factory', 'light-custom');
        svg.classList.add('light-' + mode);
        var level = L ? Math.max(0.2, (L.brightness || 100) / 100) : 1;
        leds.forEach(function (r, n) {
          var color;
          if (mode === 'off') color = '';
          else if (mode === 'factory' || mode === 'custom') color = 'hsl(' + Math.round(300 - n * (115 / (LEDS - 1))) + ' 95% 58%)';
          else if (mode === 'cycle') color = '#ff4d4d';
          else color = (L && L.color) || '#38cdd8';
          r.style.fill = color;
          glows[n].style.fill = color;
        });
        light.style.opacity = mode === 'off' ? '' : String(level);
        svg.style.setProperty('--speed', ((L && L.speed) || 4000) + 'ms');
      }
    };
  }

  global.MouseArt = { BUTTONS: BUTTONS, ORDER: ORDER, build: build };
})(window);

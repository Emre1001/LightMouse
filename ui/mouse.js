/* Top views of the supported mice as vector illustrations (own drawings, traced
   from product photos so proportions match the real hardware):

   g502   Logitech G502 X PLUS, black: angular shell, main buttons split by a
          centre spine (wheel, wheel-mode and profile button), two DPI buttons
          beside the left click, three thumb buttons on the flank, textured grips
          and the 8-LED LIGHTSYNC strip that runs across the palm and up the
          right side.
   viper  Razer Viper V3 Pro, black: symmetrical shell, wheel housing with the
          DPI LED, two thumb buttons on the left. No lighting.

   All small buttons are axis-aligned and share one size per group, so nothing
   sits crooked. Button indices match the onboard profile's assignment table. */
(function (global) {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';
  var VIEWBOX = '0 -6 300 476';

  // ------------------------------------------------------------------ G502 X PLUS
  var G_BODY = 'M160 6 C198 6 222 14 236 36 C248 60 255 110 259 168 C262 200 268 230 272 262 C278 300 276 340 268 372 ' +
    'C258 410 226 446 184 452 C150 456 118 450 98 438 C78 424 64 400 58 372 C44 356 30 334 24 306 C18 270 18 220 24 192 ' +
    'C27 186 30 182 34 178 L34 70 C34 58 40 50 50 46 C58 26 86 10 120 7 C135 6 150 6 160 6 Z';
  // LIGHTSYNC strip: across the palm, then a sharp turn up the right side.
  var G_STRIP = [[80, 296], [100, 316], [160, 326], [214, 324], [228, 300], [242, 262], [248, 222]];
  var G_STRIP_D = 'M80 296 C100 316 160 326 214 324 C228 300 242 262 248 222';
  var LEDS = 8;

  // index -> label key, hint, marker position
  var G_BUTTONS = [
    { i: 0, key: 'btn.left', hint: 'G1', dot: [100, 130] },
    { i: 1, key: 'btn.right', hint: 'G2', dot: [218, 104] },
    { i: 2, key: 'btn.middle', hint: 'G3', dot: [160, 94] },
    { i: 12, key: 'btn.scrollup', hint: '', dot: [160, 66] },
    { i: 11, key: 'btn.scrolldown', hint: '', dot: [160, 122] },
    { i: 6, key: 'btn.tiltleft', hint: '', dot: [141, 94] },
    { i: 7, key: 'btn.tiltright', hint: '', dot: [179, 94] },
    { i: 8, key: 'btn.profile', hint: 'G9', dot: [160, 186] },
    { i: 9, key: 'btn.dpiup', hint: 'G8', dot: [68, 75] },
    { i: 10, key: 'btn.dpidown', hint: 'G7', dot: [68, 127] },
    { i: 4, key: 'btn.sniper', hint: 'G6', dot: [44.5, 72] },
    { i: 5, key: 'btn.forward', hint: 'G5', dot: [44.5, 112] },
    { i: 3, key: 'btn.back', hint: 'G4', dot: [44.5, 157] }
  ];
  var G_ORDER = [0, 1, 2, 12, 11, 6, 7, 3, 5, 4, 10, 9, 8];

  var G_SHAPES = {
    0: '<path class="m-part m-btn" data-index="0" d="M58 64 C58 52 62 44 68 38 C82 22 106 10 138 8 L138 226 L58 226 Z"/>',
    1: '<path class="m-part m-btn" data-index="1" d="M182 8 C206 9 224 18 234 34 C246 58 253 108 256 166 L182 180 Z"/>',
    2: '<rect class="m-part m-wheel" data-index="2" x="148" y="60" width="24" height="68" rx="9"/>',
    8: '<rect class="m-part m-small" data-index="8" x="151" y="174" width="18" height="24" rx="5"/>',
    9: '<rect class="m-part m-small" data-index="9" x="62" y="52" width="12" height="46" rx="5"/>',
    10: '<rect class="m-part m-small" data-index="10" x="62" y="104" width="12" height="46" rx="5"/>',
    4: '<rect class="m-part m-side" data-index="4" x="38" y="58" width="13" height="28" rx="6"/>',
    5: '<rect class="m-part m-side" data-index="5" x="38" y="92" width="13" height="40" rx="6"/>',
    3: '<rect class="m-part m-side" data-index="3" x="38" y="138" width="13" height="38" rx="6"/>',
    12: '<circle class="m-part m-hit" data-index="12" cx="160" cy="66" r="8"/>',
    11: '<circle class="m-part m-hit" data-index="11" cx="160" cy="122" r="8"/>',
    6: '<circle class="m-part m-hit" data-index="6" cx="141" cy="94" r="7"/>',
    7: '<circle class="m-part m-hit" data-index="7" cx="179" cy="94" r="7"/>'
  };

  function ribs(x, y0, y1, w, step) {
    var out = '';
    for (var y = y0; y < y1; y += step) out += '<path d="M' + x + ' ' + y + 'h' + w + '"/>';
    return out;
  }

  var DEFS =
    '<defs>' +
      '<linearGradient id="lm-palm" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2d32"/><stop offset="1" stop-color="#141518"/></linearGradient>' +
      '<linearGradient id="lm-shell" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#34383e"/><stop offset="0.55" stop-color="#222428"/><stop offset="1" stop-color="#18191c"/></linearGradient>' +
      '<linearGradient id="lm-btn" x1="0" y1="0" x2="0.6" y2="1"><stop offset="0" stop-color="#3d4148"/><stop offset="1" stop-color="#222428"/></linearGradient>' +
      '<linearGradient id="lm-spine" x1="0" x2="1"><stop offset="0" stop-color="#1a1c1f"/><stop offset="0.5" stop-color="#2c2f34"/><stop offset="1" stop-color="#1a1c1f"/></linearGradient>' +
      '<linearGradient id="lm-wheel" x1="0" x2="1"><stop offset="0" stop-color="#2b2e33"/><stop offset="0.5" stop-color="#9aa1aa"/><stop offset="1" stop-color="#2b2e33"/></linearGradient>' +
      '<linearGradient id="lm-rubber" x1="0" x2="1"><stop offset="0" stop-color="#1c1e21"/><stop offset="0.5" stop-color="#3a3e44"/><stop offset="1" stop-color="#1c1e21"/></linearGradient>' +
      '<linearGradient id="lm-side" x1="0" x2="1"><stop offset="0" stop-color="#1c1e22"/><stop offset="1" stop-color="#444950"/></linearGradient>' +
      '<radialGradient id="lm-hl" cx="0.38" cy="0.22" r="0.55"><stop offset="0" stop-color="#fff" stop-opacity="0.12"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></radialGradient>' +
      '<pattern id="lm-grip" width="4" height="4" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="4" height="4" fill="#141518"/><path d="M0 0v4" stroke="#272a2f" stroke-width="1.6"/></pattern>' +
      '<filter id="lm-shadow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="10"/></filter>' +
      '<filter id="lm-glow" x="-200%" y="-200%" width="500%" height="500%"><feGaussianBlur stdDeviation="6"/></filter>' +
    '</defs>';

  var G_MARKUP =
    DEFS.replace('<defs>', '<defs><clipPath id="lm-clip"><path d="' + G_BODY + '"/></clipPath>') +
    '<ellipse class="m-shadow" cx="152" cy="240" rx="124" ry="214" filter="url(#lm-shadow)"/>' +
    '<path class="m-body" d="' + G_BODY + '"/>' +
    '<g clip-path="url(#lm-clip)">' +
      // rear panel below the light strip
      '<path class="m-rear" d="M80 296 C100 316 160 326 214 324 C222 352 228 382 232 412 L300 470 L0 470 L0 296 Z"/>' +
      // textured grips: thumb rest and right flank
      '<path fill="url(#lm-grip)" d="M0 178 L34 178 L46 182 C52 240 62 300 80 368 C70 400 60 430 50 470 L0 470 Z"/>' +
      '<path fill="url(#lm-grip)" d="M248 222 L300 205 L300 335 C270 335 236 330 214 324 C228 300 242 262 248 222 Z"/>' +
      '<ellipse cx="130" cy="140" rx="96" ry="160" fill="url(#lm-hl)"/>' +
    '</g>' +
    '<path class="m-seam" d="M214 324 C220 352 226 382 232 412"/>' +
    '<path class="m-seam" d="M46 182 C52 240 62 300 80 368"/>' +
    G_SHAPES[0] + G_SHAPES[1] +
    '<path class="m-spine" d="M142 6 H178 Q182 6 182 10 V220 Q182 226 176 226 H144 Q138 226 138 220 V10 Q138 6 142 6 Z"/>' +
    '<rect class="m-ind" x="152" y="38" width="16" height="3" rx="1.5"/>' +
    '<rect class="m-slot" x="144" y="54" width="32" height="80" rx="10"/>' +
    G_SHAPES[2] +
    '<g class="m-ribs">' + ribs(148, 64, 126, 24, 4) + '</g>' +
    '<rect class="m-mode" x="151" y="144" width="18" height="24" rx="5"/>' +
    G_SHAPES[8] + G_SHAPES[9] + G_SHAPES[10] + G_SHAPES[4] + G_SHAPES[5] + G_SHAPES[3] +
    '<path class="m-strip-groove" d="' + G_STRIP_D + '"/>' +
    '<g class="m-light"><g class="m-glows"></g><g class="m-leds"></g></g>' +
    G_SHAPES[12] + G_SHAPES[11] + G_SHAPES[6] + G_SHAPES[7] +
    '<g class="m-dots"></g>';

  // ------------------------------------------------------------------ Razer Viper V3 Pro
  var V_BODY = 'M150 10 L165 10 C196 11 224 17 240 30 C250 38 255 52 255 72 C256 130 256 190 255 232 C254 280 250 320 240 350 ' +
    'C226 400 194 450 150 450 C106 450 74 400 60 350 C50 320 46 280 45 232 C44 190 44 130 45 72 C45 52 50 38 60 30 ' +
    'C76 17 104 11 135 10 Z';
  var V_BUTTONS = [
    { i: 0, key: 'btn.left', hint: '', dot: [96, 120] },
    { i: 1, key: 'btn.right', hint: '', dot: [204, 120] },
    { i: 2, key: 'btn.middle', hint: '', dot: [150, 99] },
    { i: 5, key: 'btn.forward', hint: '', dot: [43, 184] },
    { i: 3, key: 'btn.back', hint: '', dot: [43, 249] }
  ];
  var V_SHAPES = {
    0: '<path class="m-part m-btn" data-index="0" d="M134 12 V122 Q134 136 148 136 V216 H68 Q56 216 56 204 V62 C56 46 62 36 72 30 C90 19 112 13 134 12 Z"/>',
    1: '<path class="m-part m-btn" data-index="1" d="M166 12 V122 Q166 136 152 136 V216 H232 Q244 216 244 204 V62 C244 46 238 36 228 30 C210 19 188 13 166 12 Z"/>',
    2: '<rect class="m-part m-wheel m-wheel-rubber" data-index="2" x="140" y="70" width="20" height="58" rx="6"/>',
    5: '<rect class="m-part m-side" data-index="5" x="39" y="153" width="8" height="62" rx="4"/>',
    3: '<rect class="m-part m-side" data-index="3" x="39" y="220" width="8" height="58" rx="4"/>'
  };
  var V_MARKUP =
    DEFS.replace('<defs>', '<defs><clipPath id="lm-vclip"><path d="' + V_BODY + '"/></clipPath>') +
    '<ellipse class="m-shadow" cx="150" cy="236" rx="112" ry="214" filter="url(#lm-shadow)"/>' +
    '<path class="m-body" d="' + V_BODY + '"/>' +
    '<g clip-path="url(#lm-vclip)">' +
      '<ellipse cx="132" cy="150" rx="90" ry="170" fill="url(#lm-hl)"/>' +
      '<ellipse cx="150" cy="320" rx="95" ry="120" fill="url(#lm-hl)" opacity="0.25"/>' +
    '</g>' +
    V_SHAPES[0] + V_SHAPES[1] +
    '<path class="m-housing" d="M135 10 H165 V122 Q165 134 153 134 H147 Q135 134 135 122 Z"/>' +
    '<rect class="m-dpi-led" x="145" y="39" width="10" height="4" rx="2"/>' +
    V_SHAPES[2] +
    '<g class="m-ribs">' + ribs(140, 73, 126, 20, 3.5) + '</g>' +
    V_SHAPES[5] + V_SHAPES[3] +
    '<g class="m-dots"></g>';

  var MODELS = {
    g502: { markup: G_MARKUP, buttons: G_BUTTONS, strip: G_STRIP, leds: LEDS },
    viper: { markup: V_MARKUP, buttons: V_BUTTONS, strip: null, leds: 0 }
  };

  // Evenly spaced points (by arc length) along a strip of cubic segments, with their tangent angle.
  function ledPositions(strip, count) {
    function bez(p0, p1, p2, p3, t) {
      var u = 1 - t;
      return [u * u * u * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t * t * t * p3[0],
              u * u * u * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t * t * t * p3[1]];
    }
    var pts = [];
    var segs = (strip.length - 1) / 3;
    for (var s = 0; s < segs; s++) {
      var a = strip[s * 3], b = strip[s * 3 + 1], c = strip[s * 3 + 2], d = strip[s * 3 + 3];
      for (var k = 0; k <= 100; k++) { if (s && !k) continue; pts.push(bez(a, b, c, d, k / 100)); }
    }
    var len = [0];
    for (var i = 1; i < pts.length; i++) len.push(len[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
    var total = len[len.length - 1], out = [];
    for (var n = 0; n < count; n++) {
      var target = total * (n + 0.5) / count, j = 1;
      while (len[j] < target) j++;
      var p = pts[j], q = pts[j - 1];
      out.push({ x: p[0], y: p[1], a: Math.atan2(p[1] - q[1], p[0] - q[0]) * 180 / Math.PI });
    }
    return out;
  }
  var G_POSITIONS = ledPositions(G_STRIP, LEDS);

  function build(opts) {
    opts = opts || {};
    var model = MODELS[opts.model] || MODELS.g502;
    var svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', VIEWBOX);
    svg.setAttribute('class', 'mouse-svg mouse-' + (opts.model || 'g502') + (opts.interactive ? ' interactive' : ''));
    svg.setAttribute('role', opts.interactive ? 'group' : 'img');
    svg.innerHTML = model.markup; // static drawing, no user or translated text

    var leds = [], glows = [];
    if (model.leds) {
      var ledGroup = svg.querySelector('.m-leds'), glowGroup = svg.querySelector('.m-glows');
      G_POSITIONS.forEach(function (p, n) {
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
    }

    var parts = {}, dots = {};
    var dotGroup = svg.querySelector('.m-dots');
    model.buttons.forEach(function (b) {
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
        model.buttons.forEach(function (b) { parts[b.i].setAttribute('aria-label', fn(b)); });
      },
      setLight: function (L) {
        if (!light) return;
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

  global.MouseArt = { BUTTONS: G_BUTTONS, ORDER: G_ORDER, build: build };
})(window);

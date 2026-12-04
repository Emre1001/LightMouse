/* HID usage tables: keyboard codes, consumer (media) usages and the mouse's
   built-in functions. Display names for printable keys come from the active
   keyboard layout, so a German keyboard shows "Z" where the key says Z. */
(function (global) {
  'use strict';

  // KeyboardEvent.code -> HID keyboard usage
  var CODE_TO_HID = {};
  'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').forEach(function (c, i) { CODE_TO_HID['Key' + c] = 0x04 + i; });
  '1234567890'.split('').forEach(function (c, i) { CODE_TO_HID['Digit' + c] = 0x1e + i; });
  Object.assign(CODE_TO_HID, {
    Enter: 0x28, Escape: 0x29, Backspace: 0x2a, Tab: 0x2b, Space: 0x2c, Minus: 0x2d, Equal: 0x2e,
    BracketLeft: 0x2f, BracketRight: 0x30, Backslash: 0x31, IntlHash: 0x32, Semicolon: 0x33, Quote: 0x34,
    Backquote: 0x35, Comma: 0x36, Period: 0x37, Slash: 0x38, CapsLock: 0x39,
    PrintScreen: 0x46, ScrollLock: 0x47, Pause: 0x48, Insert: 0x49, Home: 0x4a, PageUp: 0x4b, Delete: 0x4c,
    End: 0x4d, PageDown: 0x4e, ArrowRight: 0x4f, ArrowLeft: 0x50, ArrowDown: 0x51, ArrowUp: 0x52,
    NumLock: 0x53, NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadSubtract: 0x56, NumpadAdd: 0x57,
    NumpadEnter: 0x58, Numpad1: 0x59, Numpad2: 0x5a, Numpad3: 0x5b, Numpad4: 0x5c, Numpad5: 0x5d,
    Numpad6: 0x5e, Numpad7: 0x5f, Numpad8: 0x60, Numpad9: 0x61, Numpad0: 0x62, NumpadDecimal: 0x63,
    IntlBackslash: 0x64, ContextMenu: 0x65
  });
  for (var f = 1; f <= 12; f++) CODE_TO_HID['F' + f] = 0x3a + f - 1;
  for (var g = 13; g <= 24; g++) CODE_TO_HID['F' + g] = 0x68 + g - 13;

  var HID_TO_CODE = {};
  Object.keys(CODE_TO_HID).forEach(function (code) { HID_TO_CODE[CODE_TO_HID[code]] = code; });

  // Modifier bits in a HID boot report.
  var MOD_BITS = { ControlLeft: 1, ShiftLeft: 2, AltLeft: 4, MetaLeft: 8, ControlRight: 16, ShiftRight: 32, AltRight: 64, MetaRight: 128 };
  var MOD_ORDER = [
    { bit: 1 | 16, key: 'key.ctrl' }, { bit: 2 | 32, key: 'key.shift' },
    { bit: 4, key: 'key.alt' }, { bit: 64, key: 'key.altgr' }, { bit: 8 | 128, key: 'key.win' }
  ];

  // Keys whose label is a word, translated through I18n.
  var NAMED = {
    Enter: 'key.enter', Escape: 'key.esc', Backspace: 'key.backspace', Tab: 'key.tab', Space: 'key.space',
    CapsLock: 'key.caps', PrintScreen: 'key.print', ScrollLock: 'key.scroll', Pause: 'key.pause',
    Insert: 'key.insert', Home: 'key.home', PageUp: 'key.pgup', Delete: 'key.delete', End: 'key.end',
    PageDown: 'key.pgdn', NumLock: 'key.numlock', ContextMenu: 'key.menu', NumpadEnter: 'key.numenter'
  };
  var SYMBOL = { ArrowRight: '→', ArrowLeft: '←', ArrowDown: '↓', ArrowUp: '↑',
    NumpadDivide: 'Num /', NumpadMultiply: 'Num *', NumpadSubtract: 'Num −', NumpadAdd: 'Num +', NumpadDecimal: 'Num ,' };

  var layout = null;
  if (navigator.keyboard && navigator.keyboard.getLayoutMap) {
    navigator.keyboard.getLayoutMap().then(function (m) { layout = m; }).catch(function () {});
  }

  function keyName(hid) {
    var code = HID_TO_CODE[hid];
    if (!code) return '0x' + hid.toString(16).padStart(2, '0');
    if (NAMED[code]) return I18n.t(NAMED[code]);
    if (SYMBOL[code]) return SYMBOL[code];
    if (/^F\d+$/.test(code)) return code;
    if (/^Numpad\d$/.test(code)) return 'Num ' + code.slice(6);
    var label = layout && layout.get(code);
    if (label) return I18n.upper(label);
    if (/^Key/.test(code)) return code.slice(3);
    if (/^Digit/.test(code)) return code.slice(5);
    return code;
  }

  function modNames(mods) {
    var out = [];
    MOD_ORDER.forEach(function (m) { if (mods & m.bit) out.push(I18n.t(m.key)); });
    return out;
  }

  // [names...] for a combo, e.g. ['Strg', 'Umschalt', 'T']
  function comboParts(mods, key) {
    var parts = modNames(mods);
    if (key) parts.push(keyName(key));
    return parts;
  }

  var CONSUMER = [
    { usage: 0xcd, key: 'media.playpause' }, { usage: 0xb5, key: 'media.next' }, { usage: 0xb6, key: 'media.prev' },
    { usage: 0xb7, key: 'media.stop' }, { usage: 0xe9, key: 'media.volup' }, { usage: 0xea, key: 'media.voldown' },
    { usage: 0xe2, key: 'media.mute' }, { usage: 0x192, key: 'media.calc' }, { usage: 0x194, key: 'media.files' },
    { usage: 0x18a, key: 'media.mail' }, { usage: 0x223, key: 'media.home' }, { usage: 0x224, key: 'media.back' },
    { usage: 0x225, key: 'media.forward' }, { usage: 0x227, key: 'media.refresh' }, { usage: 0x221, key: 'media.search' },
    { usage: 0x6f, key: 'media.brightup' }, { usage: 0x70, key: 'media.brightdown' }
  ];

  var SPECIAL = [
    { code: 0x03, key: 'fn.dpiup', group: 'dpi' }, { code: 0x04, key: 'fn.dpidown', group: 'dpi' },
    { code: 0x05, key: 'fn.dpicycle', group: 'dpi' }, { code: 0x06, key: 'fn.dpidefault', group: 'dpi' },
    { code: 0x07, key: 'fn.dpishift', group: 'dpi' },
    { code: 0x08, key: 'fn.profilenext', group: 'profile' }, { code: 0x09, key: 'fn.profileprev', group: 'profile' },
    { code: 0x0a, key: 'fn.profilecycle', group: 'profile' },
    { code: 0x0b, key: 'fn.gshift', group: 'profile' }, { code: 0x0c, key: 'fn.battery', group: 'profile' },
    { code: 0x01, key: 'fn.tiltleft', group: 'mouse' }, { code: 0x02, key: 'fn.tiltright', group: 'mouse' },
    { code: 0x11, key: 'fn.scrollup', group: 'mouse' }, { code: 0x10, key: 'fn.scrolldown', group: 'mouse' }
  ];

  var MOUSE = [
    { mask: 1, key: 'mouse.left' }, { mask: 2, key: 'mouse.right' }, { mask: 4, key: 'mouse.middle' },
    { mask: 8, key: 'mouse.back' }, { mask: 16, key: 'mouse.forward' }
  ];

  // Ready-made shortcuts (like G HUB's "commands"). Layout-independent keys only.
  var COMMANDS = [
    { group: 'cmd.edit', items: [
      { key: 'cmd.copy', mods: 1, hid: 0x06 }, { key: 'cmd.paste', mods: 1, hid: 0x19 }, { key: 'cmd.cut', mods: 1, hid: 0x1b },
      { key: 'cmd.undo', mods: 1, hid: 0x1d }, { key: 'cmd.redo', mods: 1, hid: 0x1c }, { key: 'cmd.selectall', mods: 1, hid: 0x04 },
      { key: 'cmd.save', mods: 1, hid: 0x16 }, { key: 'cmd.find', mods: 1, hid: 0x09 }
    ] },
    { group: 'cmd.browser', items: [
      { key: 'cmd.newtab', mods: 1, hid: 0x17 }, { key: 'cmd.closetab', mods: 1, hid: 0x1a }, { key: 'cmd.reopentab', mods: 3, hid: 0x17 },
      { key: 'cmd.nexttab', mods: 1, hid: 0x2b }, { key: 'cmd.prevtab', mods: 3, hid: 0x2b },
      { key: 'cmd.zoomin', mods: 1, hid: 0x57 }, { key: 'cmd.zoomout', mods: 1, hid: 0x56 }, { key: 'cmd.zoomreset', mods: 1, hid: 0x62 }
    ] },
    { group: 'cmd.windows', items: [
      { key: 'cmd.desktop', mods: 8, hid: 0x07 }, { key: 'cmd.minimize', mods: 8, hid: 0x10 }, { key: 'cmd.taskview', mods: 8, hid: 0x2b },
      { key: 'cmd.alttab', mods: 4, hid: 0x2b }, { key: 'cmd.close', mods: 4, hid: 0x3d }, { key: 'cmd.explorer', mods: 8, hid: 0x08 },
      { key: 'cmd.lock', mods: 8, hid: 0x0f }, { key: 'cmd.snip', mods: 10, hid: 0x16 }, { key: 'cmd.taskmgr', mods: 3, hid: 0x29 },
      { key: 'cmd.clipboard', mods: 8, hid: 0x19 }, { key: 'cmd.emoji', mods: 8, hid: 0x37 }, { key: 'cmd.gamebar', mods: 8, hid: 0x0a },
      { key: 'cmd.deskleft', mods: 9, hid: 0x50 }, { key: 'cmd.deskright', mods: 9, hid: 0x4f }
    ] }
  ];

  // Every key the picker offers, in a sensible order.
  var PICKER = [];
  for (var i = 0x04; i <= 0x1d; i++) PICKER.push(i);
  for (var j = 0x1e; j <= 0x27; j++) PICKER.push(j);
  for (var k = 0x3a; k <= 0x45; k++) PICKER.push(k);
  for (var l = 0x68; l <= 0x73; l++) PICKER.push(l);
  [0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x39, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x52, 0x51, 0x50, 0x4f, 0x65,
   0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x64,
   0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x62, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0x63].forEach(function (x) { PICKER.push(x); });

  global.Keys = {
    CODE_TO_HID: CODE_TO_HID, MOD_BITS: MOD_BITS, CONSUMER: CONSUMER, SPECIAL: SPECIAL, MOUSE: MOUSE,
    COMMANDS: COMMANDS, PICKER: PICKER, keyName: keyName, modNames: modNames, comboParts: comboParts
  };
})(window);

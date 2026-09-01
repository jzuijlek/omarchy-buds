// No QML imports on purpose, so every function here runs in a plain JS harness.

// Wire values match Samsung's noise-control bytes exactly, so the daemon
// never has to translate and the panel never has to guess what a raw int meant.
var ANC_UNKNOWN = -1
var ANC_OFF = 0
var ANC_ANC = 1
var ANC_AMBIENT = 2
var ANC_ADAPTIVE = 3

// Highest schema_version this panel knows how to read.
var SUPPORTED_SCHEMA = 1

// Level the daemon reports when a bud or the case has not been heard from.
var LEVEL_UNKNOWN = -1

// nf-md-check U+F012C, the same glyph omapods measured rendering correctly at bar size.
var GLYPH_CHECK = "󰄬"

// Longest error the panel will show inside a row, and the cut that leaves room for the ellipsis.
var MAX_ERROR_CHARS = 140
var ELIDED_ERROR_CHARS = 137

function defaultBud() {
  return { level: LEVEL_UNKNOWN, charging: false, inCase: false, wearing: false }
}

function defaultCase() {
  return { level: LEVEL_UNKNOWN, charging: false }
}

// Full shape on every path, so the panel never reads undefined off a parse failure.
function defaultStatus() {
  return {
    ok: false,
    lastError: "",
    schemaVersion: 0,
    schemaTooNew: false,
    connected: false,
    deviceName: "",
    model: "",
    modelName: "",
    ancMode: ANC_UNKNOWN,
    ancModes: defaultAncModes(),
    hasCase: true,
    left: defaultBud(),
    right: defaultBud(),
    caseBattery: defaultCase(),
    spatial: null,
    seamless: null,
    codec: null
  }
}

function optionalBool(value) {
  if (value === true) return true
  if (value === false) return false
  return null
}

function codecFrom(raw) {
  if (!raw || typeof raw !== "object") return null
  var options = []
  if (Array.isArray(raw.options)) {
    for (var i = 0; i < raw.options.length; i++) {
      var option = raw.options[i]
      if (!option || typeof option !== "object") continue
      var value = String(option.value || "")
      var label = String(option.label || value)
      if (value === "") continue
      options.push({ value: value, label: label })
    }
  }
  return {
    card: String(raw.card || ""),
    active: String(raw.active || ""),
    codec: String(raw.codec || ""),
    mode: String(raw.mode || ""),
    options: options
  }
}

function intOr(value, fallback) {
  var n = parseInt(value, 10)
  return isFinite(n) ? n : fallback
}

function budFrom(raw) {
  var bud = defaultBud()
  if (!raw || typeof raw !== "object") return bud
  // available:false means the daemon has stopped hearing from this bud, so its charging and placement are stale too.
  if (raw.available !== true) return bud
  bud.level = intOr(raw.level, LEVEL_UNKNOWN)
  bud.charging = raw.charging === true
  bud.inCase = raw.in_case === true
  bud.wearing = raw.wearing === true
  return bud
}

function caseFrom(raw) {
  var c = defaultCase()
  if (!raw || typeof raw !== "object") return c
  if (raw.available !== true) return c
  c.level = intOr(raw.level, LEVEL_UNKNOWN)
  c.charging = raw.charging === true
  return c
}

// The whole of $XDG_STATE_HOME/galaxybuds/status.json, one line of compact JSON:
// {"anc_mode":1,"case":{"available":true,"charging":false,"level":88},
//  "connected":true,"device_name":"Jonathan's Buds3 Pro",
//  "left":{"available":true,"charging":false,"in_case":false,"level":74,"wearing":true},
//  "model":"buds3-pro","model_name":"Galaxy Buds 3 Pro","anc_modes":[0,2,3,1],
//  "has_case":true,
//  "right":{"available":true,"charging":false,"in_case":false,"level":81,"wearing":true},
//  "schema_version":1}
function parseStatus(raw) {
  var status = defaultStatus()
  var text = String(raw || "").trim()
  if (text === "") {
    status.lastError = "The galaxybudsd status file is empty"
    return status
  }

  var parsed
  try {
    parsed = JSON.parse(text)
  } catch (e) {
    status.lastError = "Could not read the galaxybudsd status file"
    return status
  }
  if (!parsed || typeof parsed !== "object" || parsed.schema_version === undefined) {
    status.lastError = "The galaxybudsd status file carried no schema_version"
    return status
  }

  status.schemaVersion = intOr(parsed.schema_version, 0)
  if (status.schemaVersion > SUPPORTED_SCHEMA) {
    // Newer daemon: report the version rather than draw fields we may be misreading.
    status.schemaTooNew = true
    status.lastError = "galaxybudsd speaks status schema " + status.schemaVersion + ", this panel reads " + SUPPORTED_SCHEMA
    return status
  }

  status.ok = true
  status.connected = parsed.connected === true
  status.deviceName = String(parsed.device_name || "")
  status.model = String(parsed.model || "")
  status.modelName = String(parsed.model_name || "")
  status.ancMode = intOr(parsed.anc_mode, ANC_UNKNOWN)
  status.ancModes = availableModes(parsed.anc_modes)
  status.hasCase = parsed.has_case !== false
  status.left = budFrom(parsed.left)
  status.right = budFrom(parsed.right)
  status.caseBattery = caseFrom(parsed["case"])
  status.spatial = optionalBool(parsed.spatial)
  status.seamless = optionalBool(parsed.seamless)
  status.codec = codecFrom(parsed.codec)
  return status
}

function ancModeName(mode) {
  if (mode === ANC_OFF) return "Off"
  if (mode === ANC_ANC) return "Noise Cancellation"
  if (mode === ANC_AMBIENT) return "Ambient"
  if (mode === ANC_ADAPTIVE) return "Adaptive"
  return "Unknown"
}

function ancModeVerb(mode) {
  if (mode === ANC_OFF) return "anc:off"
  if (mode === ANC_ANC) return "anc:anc"
  if (mode === ANC_AMBIENT) return "anc:ambient"
  if (mode === ANC_ADAPTIVE) return "anc:adaptive"
  return ""
}

function defaultAncModes() {
  return [ANC_OFF, ANC_AMBIENT, ANC_ADAPTIVE, ANC_ANC]
}

function isKnownAncMode(mode) {
  return mode === ANC_OFF || mode === ANC_ANC || mode === ANC_AMBIENT || mode === ANC_ADAPTIVE
}

// The daemon publishes the modes this pair actually has. An omitted key is
// the old Buds 3 Pro-only schema, so fall back to all four. An empty array
// means hide listening mode (original Buds, Buds+, Live).
function availableModes(raw) {
  if (!Array.isArray(raw)) return defaultAncModes()
  var modes = []
  for (var i = 0; i < raw.length; i++) {
    var mode = intOr(raw[i], ANC_UNKNOWN)
    if (isKnownAncMode(mode) && modes.indexOf(mode) < 0) modes.push(mode)
  }
  return modes
}

function modeIsAvailable(modes, mode) {
  return Array.isArray(modes) && modes.indexOf(mode) >= 0
}

function levelText(level) {
  return level === LEVEL_UNKNOWN ? "--" : String(level) + "%"
}

// 0 to 1 for the meter; an unknown level draws an empty track rather than a full one.
function levelFraction(level) {
  if (level === LEVEL_UNKNOWN) return 0
  return Math.max(0, Math.min(100, level)) / 100
}

function budMeta(bud) {
  if (bud.charging) return "Charging"
  if (bud.inCase) return "In case"
  if (bud.wearing) return "Wearing"
  return ""
}

// Collapse galaxybudsctl's stderr into one line the panel can show inside a row.
function elideError(text) {
  var value = String(text || "").replace(/\s+/g, " ").trim()
  return value.length > MAX_ERROR_CHARS ? value.substring(0, ELIDED_ERROR_CHARS) + "…" : value
}

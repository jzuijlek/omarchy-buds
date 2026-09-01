// Run with: deno run --allow-read tests/model.test.js
// Model.js has no exports, so it is evaluated here rather than imported.

const source = Deno.readTextFileSync(new URL("../Model.js", import.meta.url))
const Model = new Function(
  source + "; return { parseStatus, budFrom, caseFrom, defaultBud, defaultCase, ancModeName, ancModeVerb, availableModes, defaultAncModes, modeIsAvailable, levelFraction, levelText, budMeta, elideError, codecFrom, optionalBool, LEVEL_UNKNOWN, ANC_UNKNOWN, ANC_OFF, ANC_ANC, ANC_AMBIENT, ANC_ADAPTIVE, MAX_ERROR_CHARS }"
)()

let failures = 0

function check(name, actual, expected) {
  const ok = JSON.stringify(actual) === JSON.stringify(expected)
  if (!ok) {
    failures++
    console.log("FAIL " + name + "\n  expected " + JSON.stringify(expected) + "\n  got      " + JSON.stringify(actual))
  }
}

const live = '{"anc_mode":1,"case":{"available":true,"charging":false,"level":88},"connected":true,"device_name":"Jonathan’s Buds3 Pro","left":{"available":true,"charging":false,"in_case":false,"level":74,"wearing":true},"model_name":"Galaxy Buds 3 Pro","right":{"available":true,"charging":false,"in_case":false,"level":81,"wearing":true},"schema_version":1}'

const good = Model.parseStatus(live)
check("live line parses", good.ok, true)
check("live modelName", good.modelName, "Galaxy Buds 3 Pro")
check("live deviceName keeps the daemon's apostrophe", good.deviceName, "Jonathan’s Buds3 Pro")
check("live left level", good.left.level, 74)
check("live left wearing", good.left.wearing, true)
check("live case", good.caseBattery, { level: 88, charging: false })
check("live ancMode", good.ancMode, Model.ANC_ANC)
check("live line without anc_modes still offers all four", good.ancModes, Model.defaultAncModes())
check("live line without has_case still shows the case", good.hasCase, true)
check("live line without spatial hides 360 Audio", good.spatial, null)
check("live line without seamless hides Quick connect", good.seamless, null)
check("live line without codec hides the codec row", good.codec, null)

const fresh = Model.parseStatus('{"connected":false,"anc_mode":-1,"schema_version":1}')
check("fresh line parses", fresh.ok, true)
check("fresh left is the default bud", fresh.left, Model.defaultBud())
check("fresh case is unknown", fresh.caseBattery.level, Model.LEVEL_UNKNOWN)
check("fresh ancMode is Unknown", fresh.ancMode, Model.ANC_UNKNOWN)

const gone = Model.budFrom({ available: false, level: 82, charging: true, in_case: true, wearing: true })
check("unavailable bud reports no level", gone.level, Model.LEVEL_UNKNOWN)
check("unavailable bud reports no charging", gone.charging, false)
check("unavailable bud reports no in_case", gone.inCase, false)
check("unavailable bud shows no meta", Model.budMeta(gone), "")

const empty = Model.parseStatus("")
check("empty input is not ok", empty.ok, false)
check("empty input names the failure", empty.lastError !== "", true)
check("empty input still has a left bud", empty.left, Model.defaultBud())

const garbage = Model.parseStatus("not json at all")
check("garbage is not ok", garbage.ok, false)
check("garbage is not schemaTooNew", garbage.schemaTooNew, false)

const noVersion = Model.parseStatus('{"connected":true}')
check("a line with no schema_version is not ok", noVersion.ok, false)

const tooNew = Model.parseStatus('{"schema_version":2,"connected":true}')
check("a newer schema is not ok", tooNew.ok, false)
check("a newer schema is flagged", tooNew.schemaTooNew, true)
check("a newer schema reports both versions", tooNew.lastError, "galaxybudsd speaks status schema 2, this panel reads 1")

check("null parses to the default shape", Model.parseStatus("null").ok, false)

check("anc verb for Adaptive", Model.ancModeVerb(Model.ANC_ADAPTIVE), "anc:adaptive")
check("anc verb for Ambient", Model.ancModeVerb(Model.ANC_AMBIENT), "anc:ambient")
check("anc verb for Unknown is empty", Model.ancModeVerb(Model.ANC_UNKNOWN), "")
check("anc verb for a made-up mode is empty", Model.ancModeVerb(99), "")
check("available modes are Off, Ambient, Adaptive, ANC", Model.availableModes(), [Model.ANC_OFF, Model.ANC_AMBIENT, Model.ANC_ADAPTIVE, Model.ANC_ANC])
check("buds3 modes drop Ambient and Adaptive", Model.availableModes([Model.ANC_OFF, Model.ANC_ANC]), [Model.ANC_OFF, Model.ANC_ANC])
check("an empty anc_modes list hides listening mode", Model.availableModes([]), [])
check("modeIsAvailable rejects Adaptive on buds3", Model.modeIsAvailable([Model.ANC_OFF, Model.ANC_ANC], Model.ANC_ADAPTIVE), false)

const buds3 = Model.parseStatus('{"schema_version":1,"connected":true,"model":"buds3","model_name":"Galaxy Buds 3","anc_mode":1,"anc_modes":[0,1],"has_case":true,"left":{"available":true,"level":40,"charging":false,"in_case":false,"wearing":true},"right":{"available":false},"case":{"available":false}}')
check("buds3 line parses", buds3.ok, true)
check("buds3 model slug", buds3.model, "buds3")
check("buds3 published modes", buds3.ancModes, [Model.ANC_OFF, Model.ANC_ANC])

const original = Model.parseStatus('{"schema_version":1,"connected":true,"model":"buds","model_name":"Galaxy Buds","anc_mode":-1,"anc_modes":[],"has_case":false}')
check("original buds hide the case", original.hasCase, false)
check("original buds hide listening mode", original.ancModes, [])

const extras = Model.parseStatus('{"schema_version":1,"connected":true,"spatial":true,"seamless":false,"codec":{"card":"bluez_card.AA","active":"a2dp-sink","codec":"AAC","mode":"a2dp","options":[{"value":"a2dp-sink","label":"Auto"},{"value":"a2dp-sink-sbc","label":"SBC"}]}}')
check("spatial true parses", extras.spatial, true)
check("seamless false parses", extras.seamless, false)
check("codec active parses", extras.codec.active, "a2dp-sink")
check("codec options length", extras.codec.options.length, 2)
check("codec first label", extras.codec.options[0].label, "Auto")
check("optionalBool leaves omitted as null", Model.optionalBool(undefined), null)
check("codecFrom rejects garbage", Model.codecFrom("nope"), null)

check("an unknown level draws an empty track", Model.levelFraction(Model.LEVEL_UNKNOWN), 0)
check("a level above 100 is clamped", Model.levelFraction(140), 1)
check("a negative level is clamped", Model.levelFraction(-5), 0)
check("an unknown level reads as dashes", Model.levelText(Model.LEVEL_UNKNOWN), "--")

check("charging beats wearing", Model.budMeta({ charging: true, inCase: true, wearing: true }), "Charging")
check("in case beats wearing", Model.budMeta({ charging: false, inCase: true, wearing: false }), "In case")
check("wearing is shown", Model.budMeta({ charging: false, inCase: false, wearing: true }), "Wearing")

const long = Model.elideError("x\n\n   y".repeat(60))
check("an elided error is one line", long.indexOf("\n"), -1)
check("an elided error fits the row", long.length <= Model.MAX_ERROR_CHARS, true)
check("elideError copes with nothing", Model.elideError(null), "")

if (failures > 0) {
  console.log(failures + " failed")
  Deno.exit(1)
}
console.log("model.test.js: all checks passed")

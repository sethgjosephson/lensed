// The Open in Lensed button of the lensed OpenFX plugin: hands the effect's frame, lens, and look to the Lensed app and takes them back, by the host link of docs/SCENE.md.
// The files, the app, the wait window, and the answer are those of lensed_link_open to lensed_link_close (engine/lensed-ffi/src/link.rs), which the After Effects plugin uses too; this file reads the effect into the request and sets the effect from the edits.
// A host lets a plugin set its parameters only inside certain actions, so the wait for the app and the sets that follow run inside the button's instance changed action.

#include "lensed_ofx.h"

namespace lensed_ofx {

namespace {

// The host name this plugin records in meta.writtenBy of the rigs and scenes it writes.
const char *const kWriter = "lensed-ofx";
// The name of the undo step an accepted answer makes.
const char *const kUndoName = "Lensed from the app";

// A text as a JSON string.
std::string jsonString(const std::string &text) {
    std::string out = "\"";
    for (char c : text) {
        if (c == '"' || c == '\\') {
            out += '\\';
            out += c;
        } else if ((unsigned char)c < 0x20) {
            char buf[8];
            std::snprintf(buf, sizeof(buf), "\\u%04x", c);
            out += buf;
        } else {
            out += c;
        }
    }
    return out + "\"";
}

const char *jsonBool(bool v) {
    return v ? "true" : "false";
}

// The host's label, or OpenFX for a host without one.
std::string hostLabel() {
    char *label = nullptr;
    if (gProp->propGetString(gHost->host, kOfxPropLabel, 0, &label) == kOfxStatOK && label && *label) return label;
    return "OpenFX";
}

// The window the wait window sits over: the host's main window when it belongs to this thread, else this thread's active window, or null.
// A window of another thread is not taken, since a modal window over it ties the two threads' input together.
void *ownerWindow() {
#ifdef _WIN32
    void *handle = nullptr;
    if (gProp->propGetPointer(gHost->host, kOfxPropHostOSHandle, 0, &handle) == kOfxStatOK && handle && IsWindow((HWND)handle) &&
        GetWindowThreadProcessId((HWND)handle, nullptr) == GetCurrentThreadId()) return handle;
    return GetActiveWindow();
#else
    return nullptr;
#endif
}

// Shows a sentence to the user: a message window where the host has one, else a warning on the effect.
void showMessage(OfxImageEffectHandle effect, const std::string &text) {
    debugLog("link: %s", text.c_str());
    if (gMessage && gMessage->message) {
        const OfxStatus s = gMessage->message(effect, kOfxMessageMessage, "", "%s", text.c_str());
        if (s == kOfxStatOK || s == kOfxStatReplyYes || s == kOfxStatReplyNo) return;
    }
    postWarning(effect, text);
}

// The part of the link files' names that is this instance's: the process and the instance's number in it.
std::string effectName(Instance &inst) {
    static std::atomic<unsigned> count{0};
    if (!inst.linkId) inst.linkId = ++count;
#ifdef _WIN32
    const unsigned long process = GetCurrentProcessId();
#else
    const unsigned long process = 0;
#endif
    char buf[64];
    std::snprintf(buf, sizeof(buf), "lensed_%lx_%u", process, inst.linkId);
    return buf;
}

double doubleAt(OfxImageEffectHandle effect, const char *name, OfxTime time) {
    double v = 0.0;
    gParam->paramGetValueAtTime(param(effect, name), time, &v);
    return v;
}

int intAt(OfxImageEffectHandle effect, const char *name, OfxTime time) {
    int v = 0;
    gParam->paramGetValueAtTime(param(effect, name), time, &v);
    return v;
}

// The request of the link (docs/PLUGINS.md, Host link): the rig inputs of the frame and the parameter values the engine takes apart from the rig.
std::string requestOf(OfxImageEffectHandle effect, Instance &inst, const LinkFrame &f) {
    const OfxTime t = f.time;
    double tint[3] = {1.0, 1.0, 1.0}, x = 0.0, y = 0.0;
    gParam->paramGetValueAtTime(param(effect, kParamFlareTintColor), t, &tint[0], &tint[1], &tint[2]);
    gParam->paramGetValueAtTime(param(effect, kParamLightPosition), t, &x, &y);
    char *lights = nullptr;
    gParam->paramGetValueAtTime(param(effect, kParamSceneLights), t, &lights);
    std::string r = "{";
    auto put = [&](const char *key, const std::string &value) { r += (r.size() > 1 ? ",\"" : "\"") + std::string(key) + "\":" + value; };
    put("host", jsonString(hostLabel()));
    put("writer", jsonString(kWriter));
    put("effect", jsonString(effectName(inst)));
    put("frame", std::to_string(f.frame));
    put("rig", jsonString(f.rigText));
    put("overrides", jsonString(f.overrides));
    put("patch", jsonString(f.patch));
    put("viewRows", jsonString(f.viewRows));
    put("sources", std::to_string(intAt(effect, kParamSources, t)));
    put("exposure", jsonDouble(doubleAt(effect, kParamExposure, t)));
    put("threshold", jsonDouble(doubleAt(effect, kParamThreshold, t)));
    put("sourceGain", jsonDouble(doubleAt(effect, kParamSourceGain, t)));
    put("track", jsonBool(intAt(effect, kParamTrack, t) != 0));
    put("flareTint", jsonBool(intAt(effect, kParamFlareTint, t) != 0));
    put("flareTintColor", "[" + jsonDouble(tint[0]) + "," + jsonDouble(tint[1]) + "," + jsonDouble(tint[2]) + "]");
    put("ghostScale", jsonDouble(doubleAt(effect, kParamGhostScale, t)));
    // The manual source in the plate's pixels, x from the left and y from the bottom, as canonical coordinates run.
    put("manual", std::string("{\"on\":") + jsonBool(intAt(effect, kParamLight, t) != 0) + ",\"x\":" + jsonDouble(x * f.scale[0] - f.bounds.x1) + ",\"y\":" + jsonDouble(y * f.scale[1] - f.bounds.y1) +
                      ",\"sizePx\":" + jsonDouble(doubleAt(effect, kParamLightSize, t) * f.scale[0]) + ",\"brightness\":" + jsonDouble(doubleAt(effect, kParamLightBrightness, t)) +
                      ",\"width\":" + std::to_string(f.width) + ",\"height\":" + std::to_string(f.height) + "}");
    put("manualEmitter", jsonString(kManualEmitter));
    put("pixelAspect", jsonDouble(clipPixelAspect(effect, kOfxImageEffectSimpleSourceClipName)));
    put("sceneLights", jsonString(lights ? lights : ""));
    put("colorspace", std::to_string(f.colorspace));
    // The rows of the Layers group: a layer has a switch and a gain, a view row that is not a layer a switch alone.
    std::string rows;
    auto row = [&](const std::string &name, bool layer) {
        rows += (rows.empty() ? "{\"name\":" : ",{\"name\":") + jsonString(name) + ",\"on\":" + jsonBool(intAt(effect, (name + "Enable").c_str(), t) != 0) +
                ",\"gain\":" + (layer ? jsonDouble(doubleAt(effect, (name + "Gain").c_str(), t)) : "null") + "}";
    };
    for (const std::string &name : gLayers) row(name, true);
    for (const std::string &name : gViewRows)
        if (std::find(gLayers.begin(), gLayers.end(), name) == gLayers.end()) row(name, false);
    put("rows", "[" + rows + "]");
    return r + "}";
}

// Sets a double parameter unless it holds the value already, so an animated parameter the app left alone gets no key.
void setDouble(OfxImageEffectHandle effect, Instance &inst, const char *name, double v) {
    OfxParamHandle h = param(effect, name);
    double now = 0.0;
    if (!h || (gParam->paramGetValue(h, &now) == kOfxStatOK && sameNumber(now, v))) return;
    Syncing guard(inst);
    gParam->paramSetValue(h, v);
}

void setString(OfxImageEffectHandle effect, Instance &inst, const char *name, const std::string &v) {
    if (stringParam(effect, name) == v) return;
    Syncing guard(inst);
    gParam->paramSetValue(param(effect, name), v.c_str());
}

// Sets a flicker or tracking parameter from its value in the rig.
void setPluginParam(OfxImageEffectHandle effect, Instance &inst, const PluginParam &p, const std::string &value) {
    double v = 0.0;
    if (p.kind == 'b') {
        if (value == "true" || value == "false") setIntParam(effect, inst, p.name, value == "true");
    } else if (!jsonNumber(value, v)) {
        return;
    } else if (p.kind == 'l') {
        for (int i = 0; i < kFlickerLineCount; i++)
            if (kFlickerLineHz[i] == (int)std::lround(v)) setIntParam(effect, inst, p.name, i);
    } else if (p.kind == 'i') {
        setIntParam(effect, inst, p.name, (int)std::lround(v));
    } else {
        setDouble(effect, inst, p.name, v);
    }
}

// Sets the parameters from the edits of an accepted answer (docs/PLUGINS.md, Host link), one "<name>\t<JSON value>" per line.
void applyEdits(OfxImageEffectHandle effect, Instance &inst, const std::string &text, const LinkFrame &f) {
    struct Edit {
        std::string name, value;
    };
    std::vector<Edit> edits;
    for (const std::string &line : splitLines(text)) {
        const size_t tab = line.find('\t');
        if (tab != std::string::npos) edits.push_back({line.substr(0, tab), line.substr(tab + 1)});
    }
    // The text of a JSON string without escapes, which the rig file's path and the choices are.
    auto unquoted = [](const std::string &v) { return v.size() >= 2 && v.front() == '"' && v.back() == '"' ? v.substr(1, v.size() - 2) : std::string(); };
    for (const Edit &e : edits) {
        if (e.name != "rigFile") continue;
        setString(effect, inst, kParamRig, unquoted(e.value));
        // The app's rig was the rig file with the overrides and the section switches in it, so the new rig file holds them, and its Mechanism is followed.
        setString(effect, inst, kParamRigOverrides, "");
        setIntParam(effect, inst, kParamMechanismState, kMechanismFollows);
    }
    std::vector<bool> rowsBack;
    const bool haveRows = rowsOn(rigText(effect), stringParam(effect, kParamRigOverrides), rowsBack);
    const struct {
        const char *edit, *name;
    } numbers[] = {{"exposure", kParamExposure}, {"threshold", kParamThreshold}, {"sourceGain", kParamSourceGain}, {"ghostScale", kParamGhostScale}, {"manual.brightness", kParamLightBrightness}},
      switches[] = {{"flareTint", kParamFlareTint}, {"track.enabled", kParamTrack}, {"manual.on", kParamLight}};
    for (const Edit &e : edits) {
        double v = 0.0;
        std::vector<double> list;
        const bool number = jsonNumber(e.value, v), on = e.value == "true", isBool = on || e.value == "false";
        for (const auto &n : numbers)
            if (number && e.name == n.edit) setDouble(effect, inst, n.name, v);
        for (const auto &s : switches)
            if (isBool && e.name == s.edit) setIntParam(effect, inst, s.name, on);
        if (e.name == "flareTintColor" && jsonNumbers(e.value, list) && list.size() == 3) {
            double c[3] = {0.0, 0.0, 0.0};
            gParam->paramGetValue(param(effect, kParamFlareTintColor), &c[0], &c[1], &c[2]);
            if (!sameNumber(c[0], list[0]) || !sameNumber(c[1], list[1]) || !sameNumber(c[2], list[2])) {
                Syncing guard(inst);
                gParam->paramSetValue(param(effect, kParamFlareTintColor), list[0], list[1], list[2]);
            }
        } else if (e.name == "cameraFit") {
            for (int i = 0; i < 2; i++)
                if (unquoted(e.value) == kCameraFitValues[i]) setIntParam(effect, inst, kParamCameraFit, i);
        } else if (e.name == "focusDistanceMm" && number && intParam(effect, kParamFocusFrom) != kFocusRig) {
            setIntParam(effect, inst, kParamFocusFrom, kFocusDistance);
            setDouble(effect, inst, kParamFocusDistance, std::min(kFocusInfinityMm, std::max(1e-6, v)));
        } else if (e.name == "sceneUnitToMm" && number) {
            double unit = 0.0;
            gParam->paramGetValue(param(effect, kParamSceneUnit), &unit);
            if (unit > 0.0) setDouble(effect, inst, kParamSceneUnit, v);
        } else if (e.name == "plateSqueeze") {
            setIntParam(effect, inst, kParamPlateSqueeze, unquoted(e.value) == "squeezed" ? 2 : 1);
        } else if (e.name == "manual.position" && jsonNumbers(e.value, list) && list.size() == 3) {
            // The manual source back from the plate's pixels to canonical coordinates.
            const double x = (list[0] + f.bounds.x1) / f.scale[0], y = (list[1] + f.bounds.y1) / f.scale[1];
            double nowX = 0.0, nowY = 0.0;
            gParam->paramGetValue(param(effect, kParamLightPosition), &nowX, &nowY);
            if (!sameNumber(nowX, x) || !sameNumber(nowY, y)) {
                Syncing guard(inst);
                gParam->paramSetValue(param(effect, kParamLightPosition), x, y);
            }
        } else if (e.name == "manual.sizePx" && number) {
            setDouble(effect, inst, kParamLightSize, v / f.scale[0]);
        }
        for (const PluginParam &p : kFlickerParams)
            if (e.name == std::string("flicker.") + p.field) setPluginParam(effect, inst, p, e.value);
        for (const PluginParam &p : kTrackParams)
            if (e.name == std::string("track.") + p.field) setPluginParam(effect, inst, p, e.value);
        const size_t dot = e.name.rfind('.');
        if (e.name.compare(0, 4, "row.") != 0 || dot <= 4) continue;
        const std::string row = e.name.substr(4, dot - 4), part = e.name.substr(dot + 1);
        const bool layer = std::find(gLayers.begin(), gLayers.end(), row) != gLayers.end(), view = std::find(gViewRows.begin(), gViewRows.end(), row) != gViewRows.end();
        if (part == "on" && isBool && (layer || view)) {
            // A view row's Enable is its effect's switch in the rig, so it follows the rig that came back; the plate and a layer with no view row follow the row.
            const int k = view && haveRows ? rowIndex(row) : -1;
            setIntParam(effect, inst, (row + "Enable").c_str(), k >= 0 ? (rowsBack[(size_t)k] ? 1 : 0) : on);
        } else if (part == "gain" && number && layer) {
            setDouble(effect, inst, (row + "Gain").c_str(), v);
        }
    }
    syncRig(effect, inst);
}

// A link that closes when it goes out of scope.
struct OpenLink {
    LensedLink *link = nullptr;
    ~OpenLink() {
        lensed_link_close(link);
    }
};

}  // namespace

void openInApp(OfxImageEffectHandle effect, const InstancePtr &inst, OfxPropertySetHandle inArgs) {
    if (inst->linking.exchange(true)) return;
    struct Done {
        Instance &inst;
        ~Done() {
            inst.linking = false;
        }
    } done{*inst};
    LinkFrame frame;
    if (captureFrame(effect, inArgs, frame) != kOfxStatOK) {
        std::string why = frame.error.empty() ? "the host gave no image of this frame." : frame.error;
        if (why.back() != '.') why += '.';
        showMessage(effect, "Lensed: the frame could not be sent to the app: " + why);
        return;
    }
    OpenLink open;
    const std::string request = requestOf(effect, *inst, frame);
    if (lensed_link_open(request.c_str(), frame.plate.data(), (uint32_t)frame.width, (uint32_t)frame.height, frame.depthRgba.data(), frame.depthMm.data(), (uint32_t)frame.depthWidth, (uint32_t)frame.depthHeight,
                         (uint32_t)frame.depthLayers, &open.link) != LENSED_OK) {
        showMessage(effect, std::string("Lensed: ") + lensed_last_error());
        return;
    }
    debugLog("link: sent frame %lld, %s, plate %d by %d, %d depth layers", frame.frame, frame.held ? "the last render's" : "read from the host", frame.width, frame.height, frame.depthLayers);
    // The images are in their files, and the wait may be long.
    std::vector<float>().swap(frame.plate);
    std::vector<float>().swap(frame.depthRgba);
    std::vector<float>().swap(frame.depthMm);
    int32_t answer = 0;
    if (lensed_link_wait(open.link, ownerWindow(), &answer) != LENSED_OK) {
        if (!inst->destroyed) showMessage(effect, std::string("Lensed: ") + lensed_last_error());
        return;
    }
    const char *const ended = answer == LENSED_LINK_ACCEPTED ? "accepted" : answer == LENSED_LINK_CANCELLED ? "cancelled" : answer == LENSED_LINK_APP_CLOSED ? "the app closed" : "stopped";
    debugLog("link: wait ended, %s%s", ended, inst->destroyed ? ", the effect is gone" : "");
    // The host may have deleted the effect while the window was open.
    if (inst->destroyed || answer != LENSED_LINK_ACCEPTED) return;
    std::string edits;
    if (!ffiText([&](char *dst, size_t cap, size_t *len) { return lensed_link_edits(open.link, dst, cap, len); }, edits)) {
        showMessage(effect, std::string("Lensed: ") + lensed_last_error());
        return;
    }
    OfxParamSetHandle set = nullptr;
    gEffect->getParamSet(effect, &set);
    const bool grouped = gParam->paramEditBegin && gParam->paramEditEnd && gParam->paramEditBegin(set, kUndoName) == kOfxStatOK;
    applyEdits(effect, *inst, edits, frame);
    if (grouped) gParam->paramEditEnd(set);
}

}  // namespace lensed_ofx

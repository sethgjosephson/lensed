// Viewer overlay of the lensed OpenFX plugin: draws the tracked sources of the last tracked render, and the handles of Focus point and Position, which the pen drags.

#include "lensed_ofx.h"

namespace lensed_ofx {

// ---- Overlay ----

// The OpenGL functions the overlay draws with.
// On Linux they are looked up at run time in the OpenGL library the host has loaded, so the plugin links no OpenGL library and loads on a machine without one.
struct GlFunctions {
    void (*Begin)(GLenum);
    void (*End)();
    void (*Vertex2d)(GLdouble, GLdouble);
    void (*Color4d)(GLdouble, GLdouble, GLdouble, GLdouble);
    void (*LineWidth)(GLfloat);
    void (*Enable)(GLenum);
    void (*BlendFunc)(GLenum, GLenum);
    void (*PushAttrib)(GLbitfield);
    void (*PopAttrib)();
};

#if defined(_WIN32) || defined(__APPLE__)
// The functions of the OpenGL library the plugin links.
const GlFunctions *glFunctions() {
    static const GlFunctions gl = {glBegin, glEnd, glVertex2d, glColor4d, glLineWidth, glEnable, glBlendFunc, glPushAttrib, glPopAttrib};
    return &gl;
}
#else
// The address of an OpenGL function: in the libraries loaded globally, else in libGL.so.1 or libOpenGL.so.0 when the host has loaded one, else in libGL.so.1 loaded here.
void *glSymbol(const char *name) {
    if (void *f = dlsym(RTLD_DEFAULT, name)) return f;
    for (const char *library : {"libGL.so.1", "libOpenGL.so.0"}) {
        if (void *lib = dlopen(library, RTLD_LAZY | RTLD_NOLOAD)) {
            if (void *f = dlsym(lib, name)) return f;
        }
    }
    void *lib = dlopen("libGL.so.1", RTLD_LAZY);
    return lib ? dlsym(lib, name) : nullptr;
}

// The functions found on the first draw that finds all of them, or nullptr while one is missing.
const GlFunctions *glFunctions() {
    static std::mutex lock;
    static GlFunctions gl{};
    static bool found = false;
    std::lock_guard<std::mutex> guard(lock);
    if (found) return &gl;
    GlFunctions f{};
    f.Begin = reinterpret_cast<void (*)(GLenum)>(glSymbol("glBegin"));
    f.End = reinterpret_cast<void (*)()>(glSymbol("glEnd"));
    f.Vertex2d = reinterpret_cast<void (*)(GLdouble, GLdouble)>(glSymbol("glVertex2d"));
    f.Color4d = reinterpret_cast<void (*)(GLdouble, GLdouble, GLdouble, GLdouble)>(glSymbol("glColor4d"));
    f.LineWidth = reinterpret_cast<void (*)(GLfloat)>(glSymbol("glLineWidth"));
    f.Enable = reinterpret_cast<void (*)(GLenum)>(glSymbol("glEnable"));
    f.BlendFunc = reinterpret_cast<void (*)(GLenum, GLenum)>(glSymbol("glBlendFunc"));
    f.PushAttrib = reinterpret_cast<void (*)(GLbitfield)>(glSymbol("glPushAttrib"));
    f.PopAttrib = reinterpret_cast<void (*)()>(glSymbol("glPopAttrib"));
    if (!(f.Begin && f.End && f.Vertex2d && f.Color4d && f.LineWidth && f.Enable && f.BlendFunc && f.PushAttrib && f.PopAttrib)) return nullptr;
    gl = f;
    found = true;
    return &gl;
}
#endif

// Seven segment strokes of the digits 0 to 9 in a box 0.6 wide and 1 high: segments a (top), b, c, d (bottom), e, f, g (middle) as bits 0 to 6.
const unsigned char kDigitSegments[10] = {0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f};

void drawNumber(const GlFunctions &gl, long long value, double x, double y, double height) {
    const std::string text = std::to_string(value);
    const double wd = 0.6 * height, gap = 0.35 * height;
    const double seg[7][4] = {{0, 1, 1, 1}, {1, 1, 1, 0.5}, {1, 0.5, 1, 0}, {0, 0, 1, 0}, {0, 0.5, 0, 0}, {0, 1, 0, 0.5}, {0, 0.5, 1, 0.5}};
    gl.Begin(GL_LINES);
    for (size_t k = 0; k < text.size(); k++) {
        const unsigned char bits = kDigitSegments[text[k] - '0'];
        const double ox = x + k * (wd + gap);
        for (int i = 0; i < 7; i++) {
            if (!(bits & (1 << i))) continue;
            gl.Vertex2d(ox + seg[i][0] * wd, y + seg[i][1] * height);
            gl.Vertex2d(ox + seg[i][2] * wd, y + seg[i][3] * height);
        }
    }
    gl.End();
}

// What an overlay action acts on: the effect, its instance, the time, and the size of a screen pixel in canonical units.
struct Interact {
    OfxInteractHandle handle = nullptr;
    OfxImageEffectHandle effect = nullptr;
    InstancePtr inst;
    double time = 0.0;
    double scale[2] = {1.0, 1.0};
};

// The property set of an interact instance, or nullptr when the host has no interact suite.
OfxPropertySetHandle interactProps(OfxInteractHandle handle) {
    OfxPropertySetHandle props = nullptr;
    if (!gInteract || !gInteract->interactGetPropertySet || !handle || gInteract->interactGetPropertySet(handle, &props) != kOfxStatOK) return nullptr;
    return props;
}

// Reads what an action acts on from its arguments, and the effect and the pixel scale from the interact's own properties where the arguments lack them; false without an instance.
bool readInteract(const void *handle, OfxPropertySetHandle inArgs, Interact &at) {
    at.handle = (OfxInteractHandle)const_cast<void *>(handle);
    const OfxPropertySetHandle own = interactProps(at.handle);
    void *effect = nullptr;
    if (inArgs) gProp->propGetPointer(inArgs, kOfxPropEffectInstance, 0, &effect);
    if (!effect && own) gProp->propGetPointer(own, kOfxPropEffectInstance, 0, &effect);
    at.effect = (OfxImageEffectHandle)effect;
    if (!at.effect || !(at.inst = instanceOf(at.effect))) return false;
    if (inArgs) gProp->propGetDouble(inArgs, kOfxPropTime, 0, &at.time);
    double scale[2] = {0.0, 0.0};
    for (OfxPropertySetHandle props : {inArgs, own}) {
        if (!props || gProp->propGetDoubleN(props, kOfxInteractPropPixelScale, 2, scale) != kOfxStatOK) continue;
        if (scale[0] == 0.0 || scale[1] == 0.0 || !std::isfinite(scale[0]) || !std::isfinite(scale[1])) continue;
        at.scale[0] = std::fabs(scale[0]);
        at.scale[1] = std::fabs(scale[1]);
        break;
    }
    return true;
}

// Draws the tracked sources of the last tracked render at this time, as the app's sources pane does (host/web/panes/sourcesPane.js): amber on the plate, blue past its edge, violet carried, a carried one with its motion over 8 frames and the frames it has been carried; a fading one is drawn dimmer.
// Returns whether it drew any.
bool drawTracks(const Interact &at) {
    const OfxImageEffectHandle effect = at.effect;
    const InstancePtr &inst = at.inst;
    const double time = at.time;
    int show = 1, track = 0, sources = kSourcesPlate;
    gParam->paramGetValueAtTime(param(effect, kParamShowTracks), time, &show);
    gParam->paramGetValueAtTime(param(effect, kParamTrack), time, &track);
    gParam->paramGetValueAtTime(param(effect, kParamSources), time, &sources);
    if (!show || !track || !readsPlate(sources)) return false;
    std::vector<Instance::Mark> marks;
    {
        std::lock_guard<std::mutex> guard(inst->tracksLock);
        debugLog("overlay draw time %.3f: tracked sources of time %.3f, %zu marks", time, inst->tracksTime, inst->tracks.size());
        if (std::fabs(inst->tracksTime - time) > 0.25) return false;
        marks = inst->tracks;
    }
    const GlFunctions *found = glFunctions();
    if (!found) {
        debugLog("overlay draw: no OpenGL functions in this process");
        return false;
    }
    const GlFunctions &gl = *found;
    gl.PushAttrib(GL_ENABLE_BIT | GL_LINE_BIT | GL_CURRENT_BIT | GL_COLOR_BUFFER_BIT);
    gl.Enable(GL_BLEND);
    gl.BlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    gl.Enable(GL_LINE_SMOOTH);
    const double px = at.scale[0], py = at.scale[1];
    for (const Instance::Mark &m : marks) {
        if (!m.onImage) continue;
        const double alpha = 0.35 + 0.65 * m.fade;
        if (m.carried) gl.Color4d(0xc0 / 255.0, 0x8c / 255.0, 0xf0 / 255.0, alpha);
        else if (!m.inFrame) gl.Color4d(0x5f / 255.0, 0xb4 / 255.0, 0xd9 / 255.0, alpha);
        else gl.Color4d(0xe0 / 255.0, 0xa1 / 255.0, 0x3a / 255.0, alpha);
        const double r = std::max(m.radius, 6.0 * px);
        gl.LineWidth(m.carried ? 2.0f : 1.5f);
        gl.Begin(GL_LINE_LOOP);
        for (int k = 0; k < 48; k++) {
            const double a = 2.0 * 3.14159265358979323846 * k / 48.0;
            gl.Vertex2d(m.x + r * std::cos(a), m.y + r * std::sin(a));
        }
        gl.End();
        if (m.carried) {
            gl.Begin(GL_LINES);
            gl.Vertex2d(m.x, m.y);
            gl.Vertex2d(m.x + 8.0 * m.vx, m.y + 8.0 * m.vy);
            gl.End();
            gl.LineWidth(1.5f);
            drawNumber(gl, (long long)std::llround(m.carriedFrames), m.x + r + 4.0 * px, m.y + r + 2.0 * py, 11.0 * py);
        }
    }
    gl.PopAttrib();
    return true;
}

// ---- Handles ----

// The parameters with a handle; of two handles at the same distance from the pen the first is picked.
enum Handle { kHandleFocus = 0, kHandleLight = 1 };
struct HandleParam {
    const char *name, *label;
};
const HandleParam kHandles[] = {{kParamFocusPoint, "Focus point"}, {kParamLightPosition, "Position"}};
const int kHandleCount = 2;
// The radius of a drawn handle and the distance from its center the pen picks it at, in screen pixels.
const double kHandleRadius = 7.0;
const double kPickRadius = 10.0;

// Whether the host is Nuke, whose 2D position knobs carry a Viewer handle of their own.
bool hostIsNuke() {
    char *name = nullptr;
    return gHost && gProp->propGetString(gHost->host, kOfxPropName, 0, &name) == kOfxStatOK && name && std::strncmp(name, "uk.co.thefoundry.nuke", 21) == 0;
}

void requestHostHandle(OfxPropertySetHandle paramProps) {
    int has = 0;
    if (gProp->propGetInt(paramProps, kOfxParamPropHasHostOverlayHandle, 0, &has) == kOfxStatOK && has) gProp->propSetInt(paramProps, kOfxParamPropUseHostOverlayHandle, 0, 1);
}

// Whether the host draws the handle of a parameter, which the overlay then leaves to it.
bool hostDrawsHandle(OfxParamHandle h) {
    if (hostIsNuke()) return true;
    OfxPropertySetHandle props = nullptr;
    int has = 0, use = 0;
    if (gParam->paramGetPropertySet(h, &props) != kOfxStatOK || !props) return false;
    return gProp->propGetInt(props, kOfxParamPropHasHostOverlayHandle, 0, &has) == kOfxStatOK && has && gProp->propGetInt(props, kOfxParamPropUseHostOverlayHandle, 0, &use) == kOfxStatOK && use;
}

// Whether a handle shows at a time: Focus point while Focus from is Point, Position while Add manual source is on.
bool handleShown(const Interact &at, int handle) {
    int v = 0;
    if (handle == kHandleFocus) {
        gParam->paramGetValueAtTime(param(at.effect, kParamFocusFrom), at.time, &v);
        if (v != kFocusPoint) return false;
    } else {
        gParam->paramGetValueAtTime(param(at.effect, kParamLight), at.time, &v);
        if (!v) return false;
    }
    const OfxParamHandle h = param(at.effect, kHandles[handle].name);
    return h && !hostDrawsHandle(h);
}

// The value of a handle's parameter at the time, or the dragged one while the pen holds it; false when it has none.
bool handleValue(const Interact &at, int handle, double &x, double &y) {
    {
        std::lock_guard<std::mutex> guard(at.inst->dragLock);
        if (at.inst->drag.handle == handle) {
            x = at.inst->drag.x;
            y = at.inst->drag.y;
            return true;
        }
    }
    return gParam->paramGetValueAtTime(param(at.effect, kHandles[handle].name), at.time, &x, &y) == kOfxStatOK && std::isfinite(x) && std::isfinite(y);
}

// The canonical x of one unit of a position's value.
// A render reads a position as source pixels over the render scale (render), and canonical x is that times the pixel aspect ratio (OpenFX Programming Reference, Coordinate Systems).
double valueAspect(const Interact &at) {
    return clipPixelAspect(at.effect, kOfxImageEffectSimpleSourceClipName);
}

void redraw(const Interact &at) {
    if (gInteract && gInteract->interactRedraw && at.handle) gInteract->interactRedraw(at.handle);
}

// Draws the shown handles, a cross in a circle for Focus point and in a diamond for Position, each over a dark outline; returns whether it drew any.
bool drawHandles(const Interact &at) {
    struct Shown {
        int handle;
        double x, y;
    };
    std::vector<Shown> shown;
    const double aspect = valueAspect(at);
    for (int i = kHandleCount - 1; i >= 0; i--) {
        double x = 0.0, y = 0.0;
        if (handleShown(at, i) && handleValue(at, i, x, y)) shown.push_back({i, x * aspect, y});
    }
    if (shown.empty()) return false;
    const GlFunctions *found = glFunctions();
#ifdef _WIN32
    const bool context = wglGetCurrentContext() != nullptr;
#else
    const bool context = found != nullptr;
#endif
    for (const Shown &s : shown) debugLog("overlay handle %s time %.3f: canonical %.3f %.3f, pixel scale %g %g, OpenGL context %s", kHandles[s.handle].name, at.time, s.x, s.y, at.scale[0], at.scale[1], context ? "yes" : "no");
    if (!found) return false;
    const GlFunctions &gl = *found;
    gl.PushAttrib(GL_ENABLE_BIT | GL_LINE_BIT | GL_CURRENT_BIT | GL_COLOR_BUFFER_BIT);
    gl.Enable(GL_BLEND);
    gl.BlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    gl.Enable(GL_LINE_SMOOTH);
    const double rx = kHandleRadius * at.scale[0], ry = kHandleRadius * at.scale[1];
    for (const Shown &s : shown) {
        const int corners = s.handle == kHandleFocus ? 32 : 4;
        for (int pass = 0; pass < 2; pass++) {
            if (pass == 0) gl.Color4d(0.0, 0.0, 0.0, 0.6);
            else if (s.handle == kHandleFocus) gl.Color4d(0.35, 0.95, 0.45, 1.0);
            else gl.Color4d(1.0, 1.0, 1.0, 1.0);
            gl.LineWidth(pass == 0 ? 4.0f : 1.5f);
            gl.Begin(GL_LINE_LOOP);
            for (int k = 0; k < corners; k++) {
                const double a = 2.0 * 3.14159265358979323846 * k / corners;
                gl.Vertex2d(s.x + rx * std::cos(a), s.y + ry * std::sin(a));
            }
            gl.End();
            gl.Begin(GL_LINES);
            gl.Vertex2d(s.x - 1.6 * rx, s.y);
            gl.Vertex2d(s.x + 1.6 * rx, s.y);
            gl.Vertex2d(s.x, s.y - 1.6 * ry);
            gl.Vertex2d(s.x, s.y + 1.6 * ry);
            gl.End();
        }
    }
    gl.PopAttrib();
    return true;
}

// The pen's position in canonical coordinates; false when the action carries none.
bool penAt(OfxPropertySetHandle inArgs, double pen[2]) {
    return gProp->propGetDoubleN(inArgs, kOfxInteractPropPenPosition, 2, pen) == kOfxStatOK && std::isfinite(pen[0]) && std::isfinite(pen[1]);
}

// Sets a handle's parameter in one undo step: a key at the time when the parameter has keys, else its value.
void setHandle(const Interact &at, int handle, double time, double x, double y) {
    const OfxParamHandle h = param(at.effect, kHandles[handle].name);
    OfxParamSetHandle set = nullptr;
    gEffect->getParamSet(at.effect, &set);
    unsigned int keys = 0;
    if (!gParam->paramGetNumKeys || gParam->paramGetNumKeys(h, &keys) != kOfxStatOK) keys = 0;
    const bool block = gParam->paramEditBegin && gParam->paramEditEnd && gParam->paramEditBegin(set, kHandles[handle].label) == kOfxStatOK;
    OfxStatus st = kOfxStatFailed;
    if (keys > 0 && gParam->paramSetValueAtTime) st = gParam->paramSetValueAtTime(h, time, x, y);
    if (st != kOfxStatOK) st = gParam->paramSetValue(h, x, y);
    if (block) gParam->paramEditEnd(set);
    debugLog("overlay set %s to %.3f %.3f at time %.3f, %u keys, status %d", kHandles[handle].name, x, y, time, keys, (int)st);
}

// Moves the held handle with the pen; false when none is held.
bool dragTo(const Interact &at, const double pen[2]) {
    const double aspect = valueAspect(at);
    std::lock_guard<std::mutex> guard(at.inst->dragLock);
    Instance::Drag &d = at.inst->drag;
    if (d.handle < 0) return false;
    if (pen[0] != d.penX || pen[1] != d.penY) {
        d.moved = true;
        d.penX = pen[0];
        d.penY = pen[1];
        d.x = (pen[0] - d.offsetX) / aspect;
        d.y = pen[1] - d.offsetY;
    }
    d.time = at.time;
    return true;
}

// Lets go of the held handle and sets its parameter when the pen moved it; false when none is held.
// The parameter is set here alone, since a host may queue a render for every value set.
bool dropHandle(const Interact &at) {
    Instance::Drag d;
    {
        std::lock_guard<std::mutex> guard(at.inst->dragLock);
        d = at.inst->drag;
        at.inst->drag = Instance::Drag();
    }
    if (d.handle < 0) return false;
    if (d.moved) setHandle(at, d.handle, d.time, d.x, d.y);
    redraw(at);
    return true;
}

// Holds the shown handle nearest the pen within kPickRadius screen pixels.
OfxStatus penDown(const Interact &at, OfxPropertySetHandle inArgs) {
    // A drag whose pen up the host did not send ends where the pen last was.
    dropHandle(at);
    double pen[2] = {0.0, 0.0};
    if (!penAt(inArgs, pen)) return kOfxStatReplyDefault;
    const double aspect = valueAspect(at);
    Instance::Drag d;
    double nearest = kPickRadius;
    for (int i = 0; i < kHandleCount; i++) {
        double x = 0.0, y = 0.0;
        if (!handleShown(at, i) || !handleValue(at, i, x, y)) continue;
        const double dx = pen[0] - x * aspect, dy = pen[1] - y;
        const double distance = std::hypot(dx / at.scale[0], dy / at.scale[1]);
        if (distance > nearest || (d.handle >= 0 && distance == nearest)) continue;
        nearest = distance;
        d.handle = i;
        d.x = x;
        d.y = y;
        d.offsetX = dx;
        d.offsetY = dy;
    }
    debugLog("overlay pen down time %.3f: canonical %.3f %.3f, pixel scale %g %g, pixel aspect %g, handle %s", at.time, pen[0], pen[1], at.scale[0], at.scale[1], aspect, d.handle < 0 ? "none" : kHandles[d.handle].name);
    if (d.handle < 0) return kOfxStatReplyDefault;
    d.penX = pen[0];
    d.penY = pen[1];
    d.time = at.time;
    {
        std::lock_guard<std::mutex> guard(at.inst->dragLock);
        at.inst->drag = d;
    }
    redraw(at);
    return kOfxStatOK;
}

OfxStatus penMotion(const Interact &at, OfxPropertySetHandle inArgs) {
    double pen[2] = {0.0, 0.0};
    if (!penAt(inArgs, pen) || !dragTo(at, pen)) return kOfxStatReplyDefault;
    redraw(at);
    return kOfxStatOK;
}

OfxStatus penUp(const Interact &at, OfxPropertySetHandle inArgs) {
    double pen[2] = {0.0, 0.0};
    if (penAt(inArgs, pen)) dragTo(at, pen);
    return dropHandle(at) ? kOfxStatOK : kOfxStatReplyDefault;
}

// Names the parameters whose change redraws the overlay.
void slaveOverlay(const void *handle) {
    const OfxPropertySetHandle props = interactProps((OfxInteractHandle)const_cast<void *>(handle));
    if (!props) return;
    int i = 0;
    for (const char *name : {kParamFocusFrom, kParamFocusPoint, kParamLight, kParamLightPosition, kParamSources, kParamTrack, kParamShowTracks}) {
        if (gProp->propSetString(props, kOfxInteractPropSlaveToParam, i++, name) != kOfxStatOK) return;
    }
}

OfxStatus overlayMain(const char *action, const void *handle, OfxPropertySetHandle inArgs, OfxPropertySetHandle) {
    try {
        if (std::strcmp(action, kOfxActionCreateInstance) == 0) {
            slaveOverlay(handle);
            return kOfxStatReplyDefault;
        }
        const bool draw = std::strcmp(action, kOfxInteractActionDraw) == 0, down = std::strcmp(action, kOfxInteractActionPenDown) == 0;
        const bool motion = std::strcmp(action, kOfxInteractActionPenMotion) == 0, up = std::strcmp(action, kOfxInteractActionPenUp) == 0;
        const bool lost = std::strcmp(action, kOfxInteractActionLoseFocus) == 0;
        Interact at;
        if (!(draw || down || motion || up || lost) || !readInteract(handle, inArgs, at)) return kOfxStatReplyDefault;
        if (draw) {
            const bool tracks = drawTracks(at), handles = drawHandles(at);
            return tracks || handles ? kOfxStatOK : kOfxStatReplyDefault;
        }
        if (down) return penDown(at, inArgs);
        if (motion) return penMotion(at, inArgs);
        if (up) return penUp(at, inArgs);
        dropHandle(at);
    } catch (...) {
        return kOfxStatFailed;
    }
    return kOfxStatReplyDefault;
}

}  // namespace lensed_ofx

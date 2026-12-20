/*
 * audio_dev_coreaudio.c — CoreAudio device enumeration + default routing.
 *
 * Lives in baresip-sys because it is C at the FFI boundary. It is compiled
 * with the system C toolchain (clang) rather than reached through Rust FFI
 * calls: on this host the CoreAudio HAL answers device UID / stream
 * properties to clang-compiled clients but reports them as unknown to
 * rustc-compiled ones, so the enumeration has to run in C. See
 * audio_devices.rs for the safe Rust surface and the design rationale
 * (the vendored baresip audiounit module only streams the system default).
 *
 * The vendored baresip `audiounit` module ignores device names and always
 * streams the system *default* input/output, so this module lists devices
 * and promotes the user's choice to the OS default. An *open* AudioUnit
 * stream stays bound to the device it was created on, so after promoting
 * the caller must restart the call's source/player (baresip-sys `reaudio`);
 * the default-change watcher below exists so external switches (System
 * Settings, unplug/replug) rebind live audio the same way.
 */

#include <CoreAudio/CoreAudio.h>
#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <string.h>

#define SP_NAME_MAX 256
#define SP_DEV_MAX 64

/* Flat record: no pointers, trivially FFI-safe. */
struct sp_dev {
	char name[SP_NAME_MAX];
	int has_input;
	int has_output;
	int is_default_input;
	int is_default_output;
};

static AudioObjectID sp_default_id(int input)
{
	AudioObjectPropertyAddress addr = {
		input ? kAudioHardwarePropertyDefaultInputDevice
		       : kAudioHardwarePropertyDefaultOutputDevice,
		kAudioObjectPropertyScopeGlobal,
		kAudioObjectPropertyElementMain
	};
	AudioObjectID id = 0;
	UInt32 size = sizeof(id);
	OSStatus st = AudioObjectGetPropertyData(kAudioObjectSystemObject,
						 &addr, 0, NULL, &size, &id);
	return st == 0 ? id : 0;
}

static int sp_prop_size(AudioObjectID obj, AudioObjectPropertySelector sel,
			AudioObjectPropertyScope scope)
{
	AudioObjectPropertyAddress addr = { sel, scope,
					    kAudioObjectPropertyElementMain };
	UInt32 size = 0;
	OSStatus st = AudioObjectGetPropertyDataSize(obj, &addr, 0, NULL, &size);
	return st == 0 ? (int)size : -1;
}

/* True when the device has at least one stream in the given scope. */
static int sp_has_streams(AudioObjectID obj, int input)
{
	AudioObjectPropertyScope scope =
		input ? kAudioObjectPropertyScopeInput
		       : kAudioObjectPropertyScopeOutput;
	/* Modern property first, legacy fallback. */
	int size = sp_prop_size(obj, kAudioDevicePropertyStreamConfiguration, scope);
	if (size < 0)
		size = sp_prop_size(obj, kAudioDevicePropertyStreams, scope);
	return size > 0;
}

static void sp_cfstring_to_buf(CFStringRef cf, char *buf, size_t cap)
{
	if (!cf || cap == 0) {
		if (cap)
			buf[0] = '\0';
		if (cf)
			CFRelease(cf);
		return;
	}
	Boolean ok = CFStringGetCString(cf, buf, (CFIndex)cap,
				       kCFStringEncodingUTF8);
	if (!ok)
		buf[0] = '\0';
	CFRelease(cf);
}

static void sp_str_prop(AudioObjectID obj, AudioObjectPropertySelector sel,
			char *buf, size_t cap)
{
	AudioObjectPropertyAddress addr = { sel, kAudioObjectPropertyScopeGlobal,
					    kAudioObjectPropertyElementMain };
	CFStringRef cf = NULL;
	UInt32 size = sizeof(cf);
	OSStatus st = AudioObjectGetPropertyData(obj, &addr, 0, NULL, &size, &cf);
	if (st == 0 && cf != NULL) {
		sp_cfstring_to_buf(cf, buf, cap);
	} else {
		if (buf && cap)
			buf[0] = '\0';
	}
}

/* Returns the number of devices written (<= cap), or -1 on failure. */
int sp_audio_list(struct sp_dev *devs, int cap)
{
	if (!devs || cap <= 0)
		return -1;

	AudioObjectPropertyAddress addr = { kAudioHardwarePropertyDevices,
					    kAudioObjectPropertyScopeGlobal,
					    kAudioObjectPropertyElementMain };
	UInt32 size = 0;
	if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr,
					   0, NULL, &size) != 0)
		return -1;

	int total = (int)(size / sizeof(AudioObjectID));
	if (total > SP_DEV_MAX)
		total = SP_DEV_MAX;

	AudioObjectID ids[SP_DEV_MAX];
	UInt32 io = (UInt32)(total * sizeof(AudioObjectID));
	if (total > 0 &&
	    AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0,
				       NULL, &io, ids) != 0)
		return -1;
	total = (int)(io / sizeof(AudioObjectID));

	AudioObjectID def_in = sp_default_id(1);
	AudioObjectID def_out = sp_default_id(0);

	int n = 0;
	for (int i = 0; i < total && n < cap; i++) {
		struct sp_dev *d = &devs[n];
		memset(d, 0, sizeof(*d));
		sp_str_prop(ids[i], kAudioDevicePropertyDeviceNameCFString,
			    d->name, sizeof(d->name));
		d->has_input = sp_has_streams(ids[i], 1);
		d->has_output = sp_has_streams(ids[i], 0);
		if (!d->has_input && !d->has_output)
			continue; /* clock/aggregate shells */
		d->is_default_input = ids[i] == def_in;
		d->is_default_output = ids[i] == def_out;
		n++;
	}
	return n;
}

/* 0 on success; -1 if the named device does not exist or lacks the scope. */
int sp_audio_default_name(int input, char *buf, size_t cap)
{
	AudioObjectID id = sp_default_id(input);
	if (id == 0) {
		if (buf && cap)
			buf[0] = '\0';
		return -1;
	}
	sp_str_prop(id,
		    kAudioDevicePropertyDeviceNameCFString,
		    buf, cap);
	return 0;
}

static AudioObjectID sp_find_by_name(const char *name)
{
	AudioObjectPropertyAddress addr = { kAudioHardwarePropertyDevices,
					    kAudioObjectPropertyScopeGlobal,
					    kAudioObjectPropertyElementMain };
	UInt32 size = 0;
	if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr,
					   0, NULL, &size) != 0)
		return 0;
	AudioObjectID ids[SP_DEV_MAX];
	UInt32 io = size > sizeof(ids) ? sizeof(ids) : size;
	if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0,
				       NULL, &io, ids) != 0)
		return 0;
	int total = (int)(io / sizeof(AudioObjectID));
	for (int i = 0; i < total; i++) {
		char buf[SP_NAME_MAX];
		sp_str_prop(ids[i], kAudioDevicePropertyDeviceNameCFString,
			    buf, sizeof(buf));
		if (strcmp(buf, name) == 0)
			return ids[i];
	}
	return 0;
}

/* Promote the named devices to the OS defaults; NULL leaves a side alone. */
int sp_audio_set_default(const char *input, const char *output)
{
	if (input) {
		AudioObjectID id = sp_find_by_name(input);
		if (id == 0 || !sp_has_streams(id, 1))
			return -1;
		AudioObjectPropertyAddress addr = {
			kAudioHardwarePropertyDefaultInputDevice,
			kAudioObjectPropertyScopeGlobal,
			kAudioObjectPropertyElementMain
		};
		if (AudioObjectSetPropertyData(kAudioObjectSystemObject, &addr,
					       0, NULL, sizeof(id), &id) != 0)
			return -1;
	}
	if (output) {
		AudioObjectID id = sp_find_by_name(output);
		if (id == 0 || !sp_has_streams(id, 0))
			return -1;
		AudioObjectPropertyAddress addr = {
			kAudioHardwarePropertyDefaultOutputDevice,
			kAudioObjectPropertyScopeGlobal,
			kAudioObjectPropertyElementMain
		};
		if (AudioObjectSetPropertyData(kAudioObjectSystemObject, &addr,
					       0, NULL, sizeof(id), &id) != 0)
			return -1;
	}
	return 0;
}

/*
 * Default-device watcher: fires `cb(ctx)` on a CoreAudio thread whenever
 * the system default input or output device changes (user switch, unplug,
 * replug). The callback must not block — a channel send is plenty.
 * Process-single (one watcher at a time); unwatch before freeing `ctx`.
 */
typedef void (*sp_default_cb)(void *ctx);
static sp_default_cb g_notify_cb = NULL;
static void *g_notify_ctx = NULL;

static OSStatus sp_default_proc(AudioObjectID obj, UInt32 naddr,
				const AudioObjectPropertyAddress *addr,
				void *client)
{
	(void)obj;
	(void)naddr;
	(void)addr;
	if (g_notify_cb)
		g_notify_cb(client);
	return 0;
}

static const AudioObjectPropertyAddress sp_watched[2] = {
	{ kAudioHardwarePropertyDefaultInputDevice,
	  kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain },
	{ kAudioHardwarePropertyDefaultOutputDevice,
	  kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain }
};

void sp_audio_unwatch(void);

void sp_audio_watch(sp_default_cb cb, void *ctx)
{
	sp_audio_unwatch();
	g_notify_cb = cb;
	g_notify_ctx = ctx;
	for (int i = 0; i < 2; i++) {
		OSStatus err =
			AudioObjectAddPropertyListener(kAudioObjectSystemObject,
						       &sp_watched[i],
						       sp_default_proc, ctx);
		if (err != noErr)
			fprintf(stderr,
				"sp_audio_watch: AddPropertyListener failed (%d) — default-device follow is off\n",
				(int)err);
	}
}

void sp_audio_unwatch(void)
{
	if (!g_notify_cb)
		return;
	for (int i = 0; i < 2; i++)
		AudioObjectRemovePropertyListener(kAudioObjectSystemObject,
						  &sp_watched[i], sp_default_proc,
						  g_notify_ctx);
	g_notify_cb = NULL;
	g_notify_ctx = NULL;
}

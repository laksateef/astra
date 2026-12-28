#include <napi.h>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <vector>
#include <string>
#include "playback_engine.h"
#include "process_memory.h"

// Global instances (we could make these per-instance if needed)
static NativePlayback::PlaybackEngine playbackEngine;

namespace {

std::string GetObjectString(const Napi::Object& obj, const char* key, const std::string& fallback) {
    Napi::Value value = obj.Get(key);
    return value.IsString() ? value.As<Napi::String>().Utf8Value() : fallback;
}

Napi::Value ToNullableString(Napi::Env env, const std::string& value) {
    if (value.empty()) {
        return env.Null();
    }
    return Napi::String::New(env, value);
}

double GetObjectDouble(const Napi::Object& obj, const char* key, double fallback) {
    Napi::Value value = obj.Get(key);
    return value.IsNumber() ? value.As<Napi::Number>().DoubleValue() : fallback;
}

bool GetObjectBool(const Napi::Object& obj, const char* key, bool fallback) {
    Napi::Value value = obj.Get(key);
    return value.IsBoolean() ? value.As<Napi::Boolean>().Value() : fallback;
}

Napi::Object CreatePcmFormatObject(Napi::Env env, const NativePlayback::NativePcmFormat& format) {
    Napi::Object obj = Napi::Object::New(env);
    obj.Set("sampleRate", format.sampleRate > 0 ? Napi::Number::New(env, format.sampleRate) : env.Null());
    obj.Set("channels", format.channels > 0 ? Napi::Number::New(env, format.channels) : env.Null());
    obj.Set("sampleFormat", ToNullableString(env, format.sampleFormat));
    obj.Set("containerBits", format.containerBits > 0 ? Napi::Number::New(env, format.containerBits) : env.Null());
    obj.Set("validBits", format.validBits > 0 ? Napi::Number::New(env, format.validBits) : env.Null());
    obj.Set("channelMask", Napi::Number::New(env, static_cast<double>(format.channelMask)));
    obj.Set("channelLayout", ToNullableString(env, format.channelLayout));
    obj.Set("representation", ToNullableString(env, format.representation));
    return obj;
}

Napi::Object CreateOutputAttemptObject(Napi::Env env, const NativePlayback::NativeOutputAttempt& attempt) {
    Napi::Object obj = Napi::Object::New(env);
    obj.Set("index", Napi::Number::New(env, attempt.index));
    obj.Set("backend", Napi::String::New(env, attempt.backend));
    obj.Set("deviceId", ToNullableString(env, attempt.deviceId));
    obj.Set("deviceLabel", ToNullableString(env, attempt.deviceLabel));
    obj.Set("sourceFormat", CreatePcmFormatObject(env, attempt.sourceFormat));
    obj.Set("processingFormat", CreatePcmFormatObject(env, attempt.processingFormat));
    obj.Set("wireFormat", CreatePcmFormatObject(env, attempt.wireFormat));
    obj.Set("transport", ToNullableString(env, attempt.transport));
    obj.Set("probeResult", ToNullableString(env, attempt.probeResult));
    obj.Set("requestedPeriodMs", Napi::Number::New(env, attempt.requestedPeriodMs));
    obj.Set("alignedPeriodMs", Napi::Number::New(env, attempt.alignedPeriodMs));
    obj.Set("actualPeriodMs", Napi::Number::New(env, attempt.actualPeriodMs));
    obj.Set("bufferFrames", Napi::Number::New(env, attempt.bufferFrames));
    obj.Set("deviceResolved", Napi::Boolean::New(env, attempt.deviceResolved));
    obj.Set("formatNegotiated", Napi::Boolean::New(env, attempt.formatNegotiated));
    obj.Set("streamInitialized", Napi::Boolean::New(env, attempt.streamInitialized));
    obj.Set("bufferPrimed", Napi::Boolean::New(env, attempt.bufferPrimed));
    obj.Set("streamStarted", Napi::Boolean::New(env, attempt.streamStarted));
    obj.Set("finalVerified", Napi::Boolean::New(env, attempt.finalVerified));
    obj.Set("outputPolicy", Napi::String::New(env, attempt.outputPolicy));
    obj.Set("exclusiveActive", Napi::Boolean::New(env, attempt.streamStarted && attempt.finalVerified));
    obj.Set("processingActive", Napi::Boolean::New(env, attempt.outputPolicy == "processed" && attempt.streamStarted));
    obj.Set("resamplingActive", Napi::Boolean::New(env, attempt.resamplingActive));
    obj.Set("requestedSampleRate", Napi::Number::New(env, attempt.requestedSampleRate));
    obj.Set("targetSampleRate", Napi::Number::New(env, attempt.targetSampleRate));
    obj.Set("rateSelectionReason", ToNullableString(env, attempt.rateSelectionReason));
    obj.Set("failureStage", ToNullableString(env, attempt.failureStage));
    obj.Set("osErrorSymbol", ToNullableString(env, attempt.osErrorSymbol));
    obj.Set("osErrorCode", Napi::Number::New(env, static_cast<double>(attempt.osErrorCode)));
    obj.Set("message", ToNullableString(env, attempt.message));
    return obj;
}

Napi::Object CreateOutputStatusObject(Napi::Env env, const NativePlayback::NativeOutputStatus& status) {
    Napi::Object obj = Napi::Object::New(env);
    obj.Set("outputOpen", Napi::Boolean::New(env, status.outputOpen));
    obj.Set("deviceResolved", Napi::Boolean::New(env, status.deviceResolved));
    obj.Set("formatNegotiated", Napi::Boolean::New(env, status.formatNegotiated));
    obj.Set("streamInitialized", Napi::Boolean::New(env, status.streamInitialized));
    obj.Set("streamStarted", Napi::Boolean::New(env, status.streamStarted));
    obj.Set("streamRunning", Napi::Boolean::New(env, status.streamRunning));
    obj.Set("exclusiveRequested", Napi::Boolean::New(env, status.exclusiveRequested));
    obj.Set("exclusiveAcquired", Napi::Boolean::New(env, status.exclusiveAcquired));
    obj.Set("systemMixerBypassed", Napi::Boolean::New(env, status.systemMixerBypassed));
    obj.Set("sourceSamplesModified", Napi::Boolean::New(env, status.sourceSamplesModified));
    obj.Set("wireFormatCanCarrySourceExactly", Napi::Boolean::New(env, status.wireFormatCanCarrySourceExactly));
    obj.Set("bitPerfectActive", Napi::Boolean::New(env, status.bitPerfectActive));
    obj.Set("outputPolicy", Napi::String::New(env, status.processing.outputPolicy));
    obj.Set("exclusiveActive", Napi::Boolean::New(env, status.processing.exclusiveActive));
    obj.Set("processingActive", Napi::Boolean::New(env, status.processing.processingActive));
    obj.Set("resamplingActive", Napi::Boolean::New(env, status.processing.resamplingActive));
    Napi::Object processing = Napi::Object::New(env);
    processing.Set("outputPolicy", Napi::String::New(env, status.processing.outputPolicy));
    processing.Set("exclusiveActive", Napi::Boolean::New(env, status.processing.exclusiveActive));
    processing.Set("processingActive", Napi::Boolean::New(env, status.processing.processingActive));
    processing.Set("resamplingActive", Napi::Boolean::New(env, status.processing.resamplingActive));
    processing.Set("resamplerName", ToNullableString(env, status.processing.resamplerName));
    processing.Set("resamplerQuality", ToNullableString(env, status.processing.resamplerQuality));
    processing.Set("sourceSampleRate", status.processing.sourceSampleRate > 0 ? Napi::Number::New(env, status.processing.sourceSampleRate) : env.Null());
    processing.Set("targetSampleRate", status.processing.targetSampleRate > 0 ? Napi::Number::New(env, status.processing.targetSampleRate) : env.Null());
    processing.Set("requestedSampleRate", status.processing.requestedSampleRate > 0 ? Napi::Number::New(env, status.processing.requestedSampleRate) : env.Null());
    processing.Set("rateSelectionMode", Napi::String::New(env, status.processing.rateSelectionMode));
    processing.Set("rateSelectionReason", ToNullableString(env, status.processing.rateSelectionReason));
    processing.Set("processingLatencyFrames", Napi::Number::New(env, status.processing.processingLatencyFrames));
    processing.Set("gainMode", Napi::String::New(env, status.processing.gainMode));
    processing.Set("trackGainDb", Napi::Number::New(env, status.processing.trackGainDb));
    processing.Set("preampDb", Napi::Number::New(env, status.processing.preampDb));
    processing.Set("volume", Napi::Number::New(env, status.processing.volume));
    processing.Set("muted", Napi::Boolean::New(env, status.processing.muted));
    processing.Set("eqEnabled", Napi::Boolean::New(env, status.processing.eqEnabled));
    processing.Set("eqBandCount", Napi::Number::New(env, status.processing.eqBandCount));
    processing.Set("limiterEnabled", Napi::Boolean::New(env, status.processing.limiterEnabled));
    processing.Set("limiterGainReductionDb", Napi::Number::New(env, status.processing.limiterGainReductionDb));
    processing.Set("dither", ToNullableString(env, status.processing.dither));
    processing.Set("clippedSamples", Napi::Number::New(env, static_cast<double>(status.processing.clippedSamples)));
    obj.Set("processing", processing);
    obj.Set("sourceFormat", CreatePcmFormatObject(env, status.sourceFormat));
    obj.Set("processingFormat", CreatePcmFormatObject(env, status.processingFormat));
    obj.Set("wireFormat", CreatePcmFormatObject(env, status.wireFormat));
    obj.Set("backend", Napi::String::New(env, status.backend));
    obj.Set("deviceId", ToNullableString(env, status.deviceId));
    obj.Set("deviceLabel", ToNullableString(env, status.deviceLabel));
    obj.Set("transport", ToNullableString(env, status.transport));
    obj.Set("requestedPeriodMs", Napi::Number::New(env, status.requestedPeriodMs));
    obj.Set("actualPeriodMs", Napi::Number::New(env, status.actualPeriodMs));
    obj.Set("requestedPeriodFrames", Napi::Number::New(env, status.requestedPeriodFrames));
    obj.Set("actualPeriodFrames", Napi::Number::New(env, status.actualPeriodFrames));
    obj.Set("bufferFrames", Napi::Number::New(env, status.bufferFrames));
    obj.Set("failureStage", ToNullableString(env, status.failureStage));
    obj.Set("osErrorSymbol", ToNullableString(env, status.osErrorSymbol));
    obj.Set("osErrorCode", Napi::Number::New(env, static_cast<double>(status.osErrorCode)));
    obj.Set("failureSummary", ToNullableString(env, status.failureSummary));
    Napi::Array attempts = Napi::Array::New(env, status.attempts.size());
    for (size_t i = 0; i < status.attempts.size(); i++) {
        attempts.Set(i, CreateOutputAttemptObject(env, status.attempts[i]));
    }
    obj.Set("attempts", attempts);
    return obj;
}

Napi::Object CreatePlaybackSnapshotObject(Napi::Env env, const NativePlayback::PlaybackSnapshot& snapshot) {
    Napi::Object obj = Napi::Object::New(env);
    obj.Set("playbackState", Napi::String::New(env, snapshot.playbackState));
    obj.Set("currentTime", Napi::Number::New(env, snapshot.currentTime));
    obj.Set("duration", Napi::Number::New(env, snapshot.duration));
    obj.Set("sampleRate", snapshot.sampleRate > 0 ? Napi::Number::New(env, snapshot.sampleRate) : env.Null());
    obj.Set("channels", snapshot.channels > 0 ? Napi::Number::New(env, snapshot.channels) : env.Null());
    obj.Set("sampleFormat", ToNullableString(env, snapshot.sampleFormat));
    obj.Set("deviceId", ToNullableString(env, snapshot.deviceId));
    obj.Set("deviceLabel", ToNullableString(env, snapshot.deviceLabel));
    obj.Set("outputStatus", CreateOutputStatusObject(env, snapshot.outputStatus));
    return obj;
}

Napi::Object CreatePlaybackEventObject(Napi::Env env, const NativePlayback::PlaybackEvent& event) {
    Napi::Object obj = Napi::Object::New(env);
    obj.Set("type", Napi::String::New(env, event.type));
    if (!event.playbackState.empty()) {
        obj.Set("playbackState", Napi::String::New(env, event.playbackState));
    }
    if (event.currentTime > 0.0) {
        obj.Set("currentTime", Napi::Number::New(env, event.currentTime));
    }
    if (event.duration > 0.0) {
        obj.Set("duration", Napi::Number::New(env, event.duration));
    }
    if (event.sampleRate > 0) {
        obj.Set("sampleRate", Napi::Number::New(env, event.sampleRate));
    }
    if (!event.sampleFormat.empty()) {
        obj.Set("sampleFormat", Napi::String::New(env, event.sampleFormat));
    }
    if (!event.deviceId.empty()) {
        obj.Set("deviceId", Napi::String::New(env, event.deviceId));
    }
    if (!event.message.empty()) {
        obj.Set("message", Napi::String::New(env, event.message));
    }
    return obj;
}

Napi::Object CreateCapabilitiesObject(Napi::Env env) {
    std::string reason;
    const bool bitPerfectAvailable = playbackEngine.isBitPerfectAvailable(&reason);
    std::string processedReason;
    const bool processedExclusiveAvailable = playbackEngine.isProcessedExclusiveAvailable(&processedReason);
    const auto devices = playbackEngine.getOutputDevices(&reason);

    Napi::Object obj = Napi::Object::New(env);
    obj.Set("processedExclusiveAvailable", Napi::Boolean::New(env, processedExclusiveAvailable));
    obj.Set("reasonProcessedExclusiveUnavailable", processedExclusiveAvailable ? env.Null() : ToNullableString(env, processedReason));
    obj.Set("bitPerfectAvailable", Napi::Boolean::New(env, bitPerfectAvailable));
    obj.Set("reasonUnavailable", bitPerfectAvailable ? env.Null() : ToNullableString(env, reason));
    obj.Set("activeBackend", Napi::String::New(env, playbackEngine.backendKind()));
    obj.Set("selectedDeviceId", ToNullableString(env, playbackEngine.getSelectedDeviceId()));

    Napi::Array deviceArray = Napi::Array::New(env, devices.size());
    for (size_t i = 0; i < devices.size(); i++) {
        const auto& device = devices[i];
        Napi::Object entry = Napi::Object::New(env);
        entry.Set("deviceId", Napi::String::New(env, device.id));
        entry.Set("label", Napi::String::New(env, device.label));
        entry.Set("maxChannels", Napi::Number::New(env, device.maxChannels));
        entry.Set("isDefault", Napi::Boolean::New(env, device.isDefault));
        deviceArray.Set(i, entry);
    }
    obj.Set("devices", deviceArray);
    obj.Set("selectedDeviceMaxChannels", Napi::Number::New(env, playbackEngine.getSelectedDeviceMaxChannels()));

    return obj;
}

NativePlayback::TrackBuffer ParseTrackBuffer(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (
        info.Length() < 5
        || !info[0].IsTypedArray()
        || !info[1].IsNumber()
        || !info[2].IsNumber()
        || !info[3].IsString()
        || !info[4].IsNumber()
    ) {
        Napi::TypeError::New(env, "Expected Uint8Array, sampleRate, channels, sampleFormat, duration")
            .ThrowAsJavaScriptException();
        return {};
    }

    Napi::Uint8Array pcmData = info[0].As<Napi::Uint8Array>();
    const uint32_t sampleRate = info[1].As<Napi::Number>().Uint32Value();
    const uint32_t channels = info[2].As<Napi::Number>().Uint32Value();
    const std::string sampleFormat = info[3].As<Napi::String>().Utf8Value();
    const double duration = info[4].As<Napi::Number>().DoubleValue();

    NativePlayback::TrackBuffer track;
    track.format = NativePlayback::BuildTrackFormat(sampleRate, channels, sampleFormat);
    track.duration = duration;
    if (info.Length() > 5 && info[5].IsObject()) {
        const Napi::Object gain = info[5].As<Napi::Object>();
        const std::string mode = GetObjectString(gain, "mode", "off");
        track.gain.mode = mode == "normalization"
            ? NativePlayback::TrackGainMode::Normalization
            : (mode == "replaygain" ? NativePlayback::TrackGainMode::ReplayGain : NativePlayback::TrackGainMode::Off);
        track.gain.gainDb = std::clamp(GetObjectDouble(gain, "gainDb", 0.0), -24.0, 12.0);
    }
    track.data.assign(pcmData.Data(), pcmData.Data() + pcmData.ByteLength());
    if (track.duration <= 0.0 && track.format.sampleRate > 0) {
        track.duration = static_cast<double>(track.totalFrames()) / static_cast<double>(track.format.sampleRate);
    }
    return track;
}

} // namespace

// ============== Native Playback ==============

Napi::Value PlaybackGetCapabilities(const Napi::CallbackInfo& info) {
    return CreateCapabilitiesObject(info.Env());
}

Napi::Value PlaybackGetNativeAudioDiagnosticReport(const Napi::CallbackInfo& info) {
    return Napi::String::New(info.Env(), playbackEngine.getNativeAudioDiagnosticReport());
}

Napi::Value PlaybackProbeDeviceFormats(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    const std::string deviceId = info.Length() > 0 && info[0].IsString()
        ? info[0].As<Napi::String>().Utf8Value()
        : std::string();
    const uint32_t channels = info.Length() > 1 && info[1].IsNumber()
        ? info[1].As<Napi::Number>().Uint32Value()
        : 2;

    const auto probe = playbackEngine.probeDeviceFormats(deviceId, channels);

    Napi::Object obj = Napi::Object::New(env);
    obj.Set("deviceId", ToNullableString(env, probe.deviceId));
    obj.Set("deviceLabel", ToNullableString(env, probe.deviceLabel));
    obj.Set("supported", Napi::Boolean::New(env, probe.supported));
    obj.Set("reason", ToNullableString(env, probe.reason));

    Napi::Array formatArray = Napi::Array::New(env, probe.formats.size());
    for (size_t i = 0; i < probe.formats.size(); i++) {
        const auto& entry = probe.formats[i];
        Napi::Object formatObj = Napi::Object::New(env);
        formatObj.Set("sampleRate", Napi::Number::New(env, entry.sampleRate));
        formatObj.Set("channels", Napi::Number::New(env, entry.channels));
        formatObj.Set("sampleFormat", Napi::String::New(env, entry.sampleFormat));
        formatArray.Set(i, formatObj);
    }
    obj.Set("formats", formatArray);

    return obj;
}

Napi::Value PlaybackSetOutputDevice(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (info.Length() < 1 || !info[0].IsString()) {
        Napi::TypeError::New(env, "Expected device id").ThrowAsJavaScriptException();
        return env.Null();
    }

    try {
        playbackEngine.setSelectedDeviceId(info[0].As<Napi::String>().Utf8Value());
    } catch (const std::exception& error) {
        Napi::Error::New(env, error.what()).ThrowAsJavaScriptException();
        return env.Null();
    }

    return CreateCapabilitiesObject(env);
}

Napi::Value PlaybackConfigureOutput(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (info.Length() < 1 || !info[0].IsObject()) {
        Napi::TypeError::New(env, "Expected native output request").ThrowAsJavaScriptException();
        return env.Null();
    }
    const Napi::Object raw = info[0].As<Napi::Object>();
    NativePlayback::NativeOutputRequest request;
    request.policy = GetObjectString(raw, "policy", "direct") == "processed"
        ? NativePlayback::OutputPolicy::Processed
        : NativePlayback::OutputPolicy::Direct;
    const Napi::Value requestedRate = raw.Get("requestedSampleRate");
    request.requestedSampleRate = requestedRate.IsNumber()
        ? requestedRate.As<Napi::Number>().Uint32Value()
        : 0;
    playbackEngine.configureOutput(request);
    return CreateCapabilitiesObject(env);
}

Napi::Value PlaybackSetDspConfig(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (info.Length() < 1 || !info[0].IsObject()) {
        Napi::TypeError::New(env, "Expected native DSP configuration").ThrowAsJavaScriptException();
        return env.Null();
    }
    const Napi::Object raw = info[0].As<Napi::Object>();
    NativePlayback::NativeDspConfig config;
    config.volume = std::clamp(GetObjectDouble(raw, "volume", 1.0), 0.0, 1.0);
    config.muted = GetObjectBool(raw, "muted", false);
    config.eqEnabled = GetObjectBool(raw, "eqEnabled", false);
    config.preampDb = std::clamp(GetObjectDouble(raw, "preampDb", 0.0), -12.0, 12.0);
    config.limiterEnabled = GetObjectBool(raw, "limiterEnabled", true);
    const Napi::Value bandsValue = raw.Get("eqBands");
    if (bandsValue.IsArray()) {
        const Napi::Array bands = bandsValue.As<Napi::Array>();
        const uint32_t length = std::min<uint32_t>(20, bands.Length());
        config.eqBands.reserve(length);
        for (uint32_t index = 0; index < length; index++) {
            const Napi::Value bandValue = bands.Get(index);
            if (!bandValue.IsObject()) continue;
            const Napi::Object band = bandValue.As<Napi::Object>();
            config.eqBands.push_back({
                GetObjectString(band, "type", "peaking"),
                std::clamp(GetObjectDouble(band, "frequency", 1000.0), 20.0, 20000.0),
                std::clamp(GetObjectDouble(band, "gain", 0.0), -12.0, 12.0),
                std::clamp(GetObjectDouble(band, "Q", 1.0), 0.1, 18.0)
            });
        }
    }
    playbackEngine.setDspConfig(config);
    return CreatePlaybackSnapshotObject(env, playbackEngine.getSnapshot());
}

Napi::Value PlaybackSetCurrentTrackGain(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (info.Length() < 1 || !info[0].IsObject()) {
        Napi::TypeError::New(env, "Expected native track gain").ThrowAsJavaScriptException();
        return env.Null();
    }
    const Napi::Object raw = info[0].As<Napi::Object>();
    const std::string mode = GetObjectString(raw, "mode", "off");
    NativePlayback::NativeTrackGain gain;
    gain.mode = mode == "normalization"
        ? NativePlayback::TrackGainMode::Normalization
        : (mode == "replaygain" ? NativePlayback::TrackGainMode::ReplayGain : NativePlayback::TrackGainMode::Off);
    gain.gainDb = std::clamp(GetObjectDouble(raw, "gainDb", 0.0), -24.0, 12.0);
    playbackEngine.setCurrentTrackGain(gain);
    return CreatePlaybackSnapshotObject(env, playbackEngine.getSnapshot());
}

Napi::Value PlaybackLoadTrack(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    NativePlayback::TrackBuffer track = ParseTrackBuffer(info);
    if (env.IsExceptionPending()) {
        return env.Null();
    }

    playbackEngine.loadTrack(std::move(track));
    return CreatePlaybackSnapshotObject(env, playbackEngine.getSnapshot());
}

Napi::Value PlaybackPreloadNextTrack(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    NativePlayback::TrackBuffer track = ParseTrackBuffer(info);
    if (env.IsExceptionPending()) {
        return env.Null();
    }

    playbackEngine.preloadNextTrack(std::move(track));
    return env.Undefined();
}

Napi::Value PlaybackPromoteNextTrack(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (!playbackEngine.promoteNextTrack()) {
        Napi::Error::New(env, "No native preloaded next track is available.").ThrowAsJavaScriptException();
        return env.Null();
    }

    return CreatePlaybackSnapshotObject(env, playbackEngine.getSnapshot());
}

class PlaybackPlayAsyncWorker : public Napi::AsyncWorker {
public:
    PlaybackPlayAsyncWorker(Napi::Promise::Deferred deferred)
        : Napi::AsyncWorker(deferred.Env()), deferred_(std::move(deferred)) {}

    void Execute() override {
        // Runs on a libuv worker thread; V8 is free during this call.
        // On the Scarlett 4th gen and similar USB DACs, AudioOutputUnitStart
        // can take ~1s per format change. Keeping it off V8 keeps the UI responsive.
        try {
            snapshot_ = playbackEngine.play();
        } catch (const std::exception&) {
            // Deliberately not using what(): the message storage is released while the
            // stack unwinds out of play(), so the pointer is dangling by the time we get
            // here. Long messages are visibly corrupted, short ones silently read freed
            // memory. The engine keeps an owned copy for exactly this reason.
            errorMessage_ = playbackEngine.takeLastPlayError();
            if (errorMessage_.empty()) {
                errorMessage_ = "Native playback start failed.";
            }
        } catch (...) {
            errorMessage_ = playbackEngine.takeLastPlayError();
            if (errorMessage_.empty()) {
                errorMessage_ = "Native playback start failed with an unknown error.";
            }
        }
    }

    void OnOK() override {
        Napi::HandleScope scope(Env());
        if (!errorMessage_.empty()) {
            deferred_.Reject(Napi::Error::New(Env(), errorMessage_).Value());
            return;
        }
        deferred_.Resolve(CreatePlaybackSnapshotObject(Env(), snapshot_));
    }

    void OnError(const Napi::Error& error) override {
        Napi::HandleScope scope(Env());
        deferred_.Reject(error.Value());
    }

private:
    Napi::Promise::Deferred deferred_;
    NativePlayback::PlaybackSnapshot snapshot_ {};
    std::string errorMessage_;
};

Napi::Value PlaybackPlay(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    auto deferred = Napi::Promise::Deferred::New(env);
    auto* worker = new PlaybackPlayAsyncWorker(deferred);
    worker->Queue();
    return deferred.Promise();
}

Napi::Value PlaybackPause(const Napi::CallbackInfo& info) {
    return CreatePlaybackSnapshotObject(info.Env(), playbackEngine.pause());
}

Napi::Value PlaybackStop(const Napi::CallbackInfo& info) {
    return CreatePlaybackSnapshotObject(info.Env(), playbackEngine.stop());
}

Napi::Value PlaybackSeek(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    if (info.Length() < 1 || !info[0].IsNumber()) {
        Napi::TypeError::New(env, "Expected seek time in seconds").ThrowAsJavaScriptException();
        return env.Null();
    }

    return CreatePlaybackSnapshotObject(env, playbackEngine.seek(info[0].As<Napi::Number>().DoubleValue()));
}

Napi::Value PlaybackClearNextTrack(const Napi::CallbackInfo& info) {
    playbackEngine.clearNextTrack();
    return info.Env().Undefined();
}

Napi::Value PlaybackGetSnapshot(const Napi::CallbackInfo& info) {
    return CreatePlaybackSnapshotObject(info.Env(), playbackEngine.getSnapshot());
}

Napi::Value PlaybackDrainEvents(const Napi::CallbackInfo& info) {
    Napi::Env env = info.Env();
    const auto events = playbackEngine.drainEvents();
    Napi::Array result = Napi::Array::New(env, events.size());
    for (size_t i = 0; i < events.size(); i++) {
        result.Set(i, CreatePlaybackEventObject(env, events[i]));
    }
    return result;
}

// ============== Module Init ==============

Napi::Object Init(Napi::Env env, Napi::Object exports) {
    // Native playback
    Napi::Object playbackExports = Napi::Object::New(env);
    playbackExports.Set("getCapabilities", Napi::Function::New(env, PlaybackGetCapabilities));
    playbackExports.Set("getNativeAudioDiagnosticReport", Napi::Function::New(env, PlaybackGetNativeAudioDiagnosticReport));
    playbackExports.Set("setOutputDevice", Napi::Function::New(env, PlaybackSetOutputDevice));
    playbackExports.Set("configureOutput", Napi::Function::New(env, PlaybackConfigureOutput));
    playbackExports.Set("setDspConfig", Napi::Function::New(env, PlaybackSetDspConfig));
    playbackExports.Set("setCurrentTrackGain", Napi::Function::New(env, PlaybackSetCurrentTrackGain));
    playbackExports.Set("probeDeviceFormats", Napi::Function::New(env, PlaybackProbeDeviceFormats));
    playbackExports.Set("loadTrack", Napi::Function::New(env, PlaybackLoadTrack));
    playbackExports.Set("preloadNextTrack", Napi::Function::New(env, PlaybackPreloadNextTrack));
    playbackExports.Set("promoteNextTrack", Napi::Function::New(env, PlaybackPromoteNextTrack));
    playbackExports.Set("play", Napi::Function::New(env, PlaybackPlay));
    playbackExports.Set("pause", Napi::Function::New(env, PlaybackPause));
    playbackExports.Set("stop", Napi::Function::New(env, PlaybackStop));
    playbackExports.Set("seek", Napi::Function::New(env, PlaybackSeek));
    playbackExports.Set("clearNextTrack", Napi::Function::New(env, PlaybackClearNextTrack));
    playbackExports.Set("getPlaybackSnapshot", Napi::Function::New(env, PlaybackGetSnapshot));
    playbackExports.Set("drainEvents", Napi::Function::New(env, PlaybackDrainEvents));
    exports.Set("playback", playbackExports);

    exports.Set("processMemory", ProcessMemory::Register(env));

    return exports;
}

NODE_API_MODULE(visualizer_dsp, Init)

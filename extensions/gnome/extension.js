import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import CaptureOverlay from './overlay.js';
import {Recorder} from './recorder.js';

import {
    loadQuality,
    getQuality,
    nextQuality,
    getAudioEnabled,
    toggleAudio,
    FPS
} from './quality.js';

export default class RustCapture extends CaptureOverlay {
    enable() {
        loadQuality();

        this._recorder = new Recorder();
        this._recordingDelay = 0;
        this._qualityButton = null;
        this._audioButton = null;

        super.enable();
    }

    disable() {
        if (this._recordingDelay) {
            GLib.source_remove(
                this._recordingDelay
            );

            this._recordingDelay = 0;
        }

        this._recorder?.dispose();
        this._recorder = null;

        super.disable();
    }

    Close() {
        this._qualityButton = null;
        this._audioButton = null;

        super.Close();
    }

    Toggle() {
        if (this._recordingDelay)
            return;

        if (this._recorder?.active) {
            this._recorder.stop();
            return;
        }

        super.Toggle();
    }

    _buildToolbar() {
        super._buildToolbar();

        this._qualityButton = new St.Button({
            reactive: true,
            can_focus: true,
            track_hover: true,
            visible: false,
            style_class: 'rc-quality-button',
            accessible_name: 'Change recording quality'
        });

        this._qualityButton.set_size(260, 38);

        this._qualityButton.set_position(
            this._toolbarX + 51,
            this._toolbarY - 50
        );

        this._safeClick(
            this._qualityButton,
            () => {
                nextQuality();
                this._updateQualityButton();
            }
        );

        this._overlay.add_child(
            this._qualityButton
        );

        this._audioButton = new St.Button({
            reactive: true,
            can_focus: true,
            track_hover: true,
            visible: false,
            style_class: 'rc-audio-button',
            accessible_name: 'Toggle system audio'
        });

        this._audioButton.set_size(130, 38);

        this._audioButton.set_position(
            this._toolbarX + 319,
            this._toolbarY - 50
        );

        this._safeClick(
            this._audioButton,
            () => {
                toggleAudio();
                this._updateAudioButton();
            }
        );

        this._overlay.add_child(
            this._audioButton
        );

        this._updateQualityButton();
        this._updateAudioButton();
    }

    _updateButtons() {
        super._updateButtons();

        this._updateQualityButton();
        this._updateAudioButton();
    }

    _updateQualityButton() {
        if (!this._qualityButton)
            return;

        const quality = getQuality();

        this._qualityButton.set_label(
            `${quality.name} · ${quality.bitrate / 1000} Mbps · ${FPS} FPS`
        );

        if (this._type === 'video') {
            this._qualityButton.show();
        } else {
            this._qualityButton.hide();
        }
    }

    _updateAudioButton() {
        if (!this._audioButton)
            return;

        const enabled = getAudioEnabled();

        this._audioButton.set_label(
            enabled ? 'Audio ON' : 'Audio OFF'
        );

        if (enabled) {
            this._audioButton.add_style_class_name(
                'audio-enabled'
            );
        } else {
            this._audioButton.remove_style_class_name(
                'audio-enabled'
            );
        }

        if (this._type === 'video') {
            this._audioButton.show();
        } else {
            this._audioButton.hide();
        }
    }

    _capture() {
        if (this._type === 'screenshot') {
            super._capture();
            return;
        }

        if (!this._selection) {
            this._setHint(
                'Select an area first'
            );

            return;
        }

        if (this._mode === 'window' &&
            !this._selectedWindow) {

            this._setHint(
                'Click a window first'
            );

            return;
        }

        if (this._recorder.active)
            return;

        const fullscreen =
            this._mode === 'fullscreen';

        const region = {
            x: Math.max(
                0,
                Math.floor(this._selection.x)
            ),

            y: Math.max(
                0,
                Math.floor(this._selection.y)
            ),

            w: Math.round(this._selection.w),

            h: Math.round(this._selection.h)
        };

        region.w = Math.min(
            region.w,
            this._width - region.x
        );

        region.h = Math.min(
            region.h,
            this._height - region.y
        );

        if (region.w < 16 || region.h < 16) {
            this._setHint(
                'Selected area is too small'
            );

            return;
        }

        this.Close();

        this._recordingDelay = GLib.timeout_add(
            GLib.PRIORITY_DEFAULT,
            200,
            () => {
                this._recordingDelay = 0;

                if (!this._recorder)
                    return GLib.SOURCE_REMOVE;

                try {
                    this._recorder.start(
                        region,
                        fullscreen
                    );
                } catch (error) {
                    console.error(
                        `RustCapture: ${error.stack}`
                    );

                    Main.notify(
                        'RustCapture',
                        'Unable to start recording'
                    );
                }

                return GLib.SOURCE_REMOVE;
            }
        );
    }
}
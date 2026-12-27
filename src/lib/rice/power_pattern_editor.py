"""Native rice editor; opened only after the CLI authenticates with polkit."""
import json
from pathlib import Path
import subprocess
import threading

import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, Gdk, GLib
import power_patterns as patterns

TITLES = {'shutdown': 'Shut down', 'restart': 'Restart'}


class Editor(Gtk.Window):
    def __init__(self, helper):
        super().__init__(title='Power click patterns')
        self.helper = helper
        self.data = patterns.load()
        self.original = self.data.copy()
        self.recording = None
        self.active_action = None
        self.set_name('power-pattern-editor')
        self.set_type_hint(Gdk.WindowTypeHint.DIALOG)
        self.set_default_size(480, 600)
        self.set_position(Gtk.WindowPosition.CENTER)
        self.connect('destroy', lambda _: Gtk.main_quit())
        Gtk.Settings.get_default().set_property('gtk-application-prefer-dark-theme', True)
        css = Gtk.CssProvider()
        css.load_from_path(str(Path(__file__).with_name('panels.css')))
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), css, 600)
        css = Gtk.CssProvider()
        css.load_from_data(b'''
            #power-pattern-editor { background: #191919; }
            .pattern-card { background: #222222; border: 1px solid #373737; border-radius: 12px; padding: 16px; }
            .pattern-chip { background: #343434; border-radius: 6px; padding: 5px 9px; font-size: 12px; font-weight: 600; }
            .capture { background: #252525; border: 1px dashed #737373; border-radius: 12px; padding: 18px; }
            .capture:focus { border-color: #eeeeee; }
            .badge { color: #bdbdbd; font-size: 10px; }
        ''')
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), css, 601)
        outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.add(outer)
        scroll = Gtk.ScrolledWindow()
        scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        outer.pack_start(scroll, True, True, 0)
        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin=24)
        scroll.add(self.body)
        self.body.pack_start(self.label('Power click patterns', 'title'), False, False, 0)
        self.intro = self.label('Your clicks, your power actions.\nOrdinary clicks on the power icon do nothing.', 'subtitle')
        self.body.pack_start(self.intro, False, False, 0)
        self.status = self.label('Root authentication required to save changes.', 'subtitle')
        self.body.pack_start(self.status, False, False, 0)
        self.cards = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.content = Gtk.Stack()
        self.content.set_homogeneous(False)
        self.content.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self.body.pack_start(self.content, False, False, 0)
        self.content.add_named(self.cards, 'actions')
        self.badges = {}
        for action, title in TITLES.items():
            card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
            card.get_style_context().add_class('pattern-card')
            header = Gtk.Box(spacing=10)
            icon = Gtk.Image.new_from_icon_name('system-shutdown-symbolic' if action == 'shutdown' else 'system-reboot-symbolic', Gtk.IconSize.LARGE_TOOLBAR)
            header.pack_start(icon, False, False, 0)
            header.pack_start(self.label(title, 'row-title'), True, True, 0)
            badge = self.label('', 'badge')
            self.badges[action] = badge
            header.pack_end(badge, False, False, 0)
            card.pack_start(header, False, False, 0)
            row = Gtk.Box(spacing=8)
            row.pack_start(self.button('Record pattern', lambda _, a=action: self.begin(a), 'secondary'), True, True, 0)
            row.pack_end(self.button('Disable', lambda _, a=action: self.disable(a)), False, False, 0)
            card.pack_start(row, False, False, 0)
            self.cards.pack_start(card, False, False, 0)
        self.recorder = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        self.recorder.set_no_show_all(True)
        self.content.add_named(self.recorder, 'record')
        self.step = self.label('', 'row-title')
        self.recorder.pack_start(self.step, False, False, 0)
        self.preview = Gtk.FlowBox()
        self.preview.set_selection_mode(Gtk.SelectionMode.NONE)
        self.preview.set_max_children_per_line(10)
        self.preview.set_min_children_per_line(1)
        self.recorder.pack_start(self.preview, False, False, 0)
        pad = Gtk.EventBox(can_focus=True)
        pad.get_style_context().add_class('capture')
        pad.set_size_request(-1, 80)
        pad.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
        pad_label = self.label('Click here to record\nLeft · Middle · Right  /  or use L, M, R keys', 'row-title')
        pad_label.set_margin_start(18)
        pad_label.set_margin_end(18)
        pad.add(pad_label)
        pad.connect('button-press-event', self.capture)
        pad.connect('key-press-event', self.key)
        pad.set_tooltip_text('Only clicks inside this area are recorded. No power action runs here.')
        self.recorder.pack_start(pad, False, False, 0)
        self.pad = pad
        tools = Gtk.Box(spacing=6)
        tools.pack_start(self.button('Undo', lambda _: self.undo()), False, False, 0)
        tools.pack_start(self.button('Start over', lambda _: self.begin(self.active_action)), False, False, 0)
        tools.pack_end(self.button('Cancel', lambda _: self.end_recording()), False, False, 0)
        self.recorder.pack_start(tools, False, False, 0)
        self.next_button = self.button('Continue', lambda _: self.advance(), 'secondary')
        self.recorder.pack_start(self.next_button, False, False, 0)
        self.body.pack_start(self.label('HOW IT WORKS', 'section'), False, False, 0)
        self.body.pack_start(self.label('Record 4–20 clicks, then repeat to confirm.\nOn the bar, pause for 2 seconds to start fresh.\nPatterns stay hidden here until you record a new one.', 'subtitle'), False, False, 0)
        footer = Gtk.Box(spacing=10, margin=20)
        footer.pack_start(self.button('Close', lambda _: self.destroy()), False, False, 0)
        self.save = self.button('Save changes…', lambda _: self.submit(), 'primary')
        footer.pack_end(self.save, False, False, 0)
        outer.pack_end(footer, False, False, 0)
        self.refresh()
        self.show_all()

    @staticmethod
    def label(text, css):
        widget = Gtk.Label(label=text, xalign=0)
        widget.set_line_wrap(True)
        widget.set_max_width_chars(46)
        widget.get_style_context().add_class(css)
        return widget

    @staticmethod
    def button(text, callback, css=None):
        widget = Gtk.Button(label=text)
        if css:
            widget.get_style_context().add_class(css)
        widget.connect('clicked', callback)
        return widget

    def refresh(self):
        for action, badge in self.badges.items():
            badge.set_text('PATTERN SET' if self.data[action] else 'DISABLED')
        self.save.set_sensitive(self.data != self.original and self.recording is None)

    def begin(self, action):
        self.active_action = action
        self.recording = patterns.Recording()
        self.cards.set_sensitive(False)
        self.intro.hide()
        self.recorder.set_no_show_all(False)
        self.recorder.show_all()
        self.content.set_visible_child_name('record')
        self.status.set_text('Recording only — no shutdown or restart will run here.')
        self.update_preview()
        self.pad.grab_focus()
        self.refresh()

    def end_recording(self):
        self.recording = None
        self.content.set_visible_child_name('actions')
        self.recorder.hide()
        self.recorder.set_no_show_all(True)
        self.cards.set_sensitive(True)
        self.intro.show()
        self.refresh()

    def disable(self, action):
        self.data[action] = ''
        self.status.set_text(TITLES[action] + ' will be disabled when you save.')
        self.refresh()

    def update_preview(self):
        for child in self.preview.get_children():
            child.destroy()
        sequence = self.recording.sequence
        for value in sequence:
            self.preview.add(self.label(value, 'pattern-chip'))
        if not sequence:
            self.preview.add(self.label('Waiting for clicks…', 'subtitle'))
        self.preview.show_all()
        phase = '2 / 2 · Repeat to confirm' if self.recording.confirming else '1 / 2 · Record a pattern'
        self.step.set_text(TITLES[self.active_action] + '  ·  ' + phase)
        self.next_button.set_label('Use this pattern' if self.recording.confirming else 'Continue to confirmation')
        self.next_button.set_sensitive(len(sequence) >= 4)

    def capture(self, _, event):
        if event.type == Gdk.EventType.BUTTON_PRESS and event.button in (1, 2, 3):
            self.record_click({1:'L', 2:'M', 3:'R'}[event.button])
        self.pad.grab_focus()
        return True

    def key(self, _, event):
        value = (Gdk.keyval_name(event.keyval) or '').upper()
        if value in ('L', 'M', 'R'):
            self.record_click(value)
            return True
        return False

    def record_click(self, value):
        self.recording.add(value)
        self.update_preview()

    def undo(self):
        self.recording.sequence = self.recording.sequence[:-1]
        self.update_preview()

    def advance(self):
        try:
            value = self.recording.next()
            if value is not None:
                candidate = dict(self.data, **{self.active_action: value})
                patterns.validate(candidate)
                self.data = candidate
                self.end_recording()
                self.status.set_text('Pattern confirmed. Save changes to activate it.')
                return
        except ValueError as exc:
            self.status.set_text(str(exc))
        self.update_preview()
        self.pad.grab_focus()

    def submit(self):
        value = patterns.validate(self.data.copy())
        self.get_child().set_sensitive(False)
        self.status.set_text('Enter the root password in the system prompt…')
        def commit():
            error = ''
            try:
                subprocess.run(['pkexec', '--user', 'root', str(self.helper), 'save'], input=json.dumps(value), text=True, check=True)
            except (OSError, subprocess.SubprocessError):
                error = 'Not saved. Authentication was cancelled or saving failed.'
            GLib.idle_add(self.finished, value, error)
        threading.Thread(target=commit, daemon=True).start()

    def finished(self, value, error):
        if self.get_visible():
            if not error:
                self.original = value
            self.get_child().set_sensitive(True)
            self.status.set_text(error or 'Saved. Your power icon is ready.')
            self.refresh()
        return False

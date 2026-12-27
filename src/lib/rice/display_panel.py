#!/usr/bin/env python3
"""External displays: mirror or extend. Everything else lives in the native bar."""
import concurrent.futures
import json
from pathlib import Path
import sys
import gi
gi.require_version('Gtk', '3.0')
gi.require_version('GtkLayerShell', '0.1')
from gi.repository import Gtk, Gdk, Gio, GLib, GtkLayerShell, Pango
import display

POOL = concurrent.futures.ThreadPoolExecutor(max_workers=1)
ROOT = Path(__file__).parent


def make_label(text,css=None):
    label=Gtk.Label(label=str(text),xalign=0)
    label.set_max_width_chars(28)
    label.set_ellipsize(Pango.EllipsizeMode.END)
    if css:label.get_style_context().add_class(css)
    return label


def make_icon(name,size=20):
    icon=Gtk.Image.new_from_icon_name(name,Gtk.IconSize.BUTTON)
    icon.set_pixel_size(size)
    return icon


def make_icon_button(icon,tip,fn):
    button=Gtk.Button()
    button.get_style_context().add_class('icon-button')
    button.set_tooltip_text(tip)
    button.add(make_icon(icon,16))
    button.connect('clicked',lambda *_:fn())
    return button


def make_section(body,title):
    body.pack_start(make_label(title,'section'),False,False,0)
    group=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=2)
    group.get_style_context().add_class('group')
    body.pack_start(group,False,False,0)
    return group


def make_row(parent,title,subtitle,icon,fn=None,selected=False,tail=None):
    row=Gtk.Button() if fn else Gtk.Box()
    row.get_style_context().add_class('device-row')
    if selected:row.get_style_context().add_class('selected')
    box=Gtk.Box(spacing=12)
    box.pack_start(make_icon(icon),False,False,0)
    text=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=4)
    text.pack_start(make_label(title,'row-title'),False,False,0)
    if subtitle:
        sub=make_label(subtitle,'subtitle')
        sub.set_tooltip_text(subtitle)
        text.pack_start(sub,False,False,0)
    box.pack_start(text,True,True,0)
    if tail:box.pack_end(tail,False,False,0)
    elif selected:box.pack_end(make_icon('object-select-symbolic',16),False,False,0)
    elif fn:box.pack_end(make_icon('go-next-symbolic',14),False,False,0)
    if fn:
        row.add(box)
        row.set_tooltip_text(title + (f' · {subtitle}' if subtitle else ''))
        row.connect('clicked',lambda *_:fn())
    else:row.pack_start(box,True,True,0)
    parent.pack_start(row,False,False,0)
    return row


def make_action_button(parent,title,fn,primary=False):
    button=Gtk.Button(label=title)
    button.set_tooltip_text(title)
    button.get_style_context().add_class('primary' if primary else 'secondary')
    button.connect('clicked',lambda *_:fn())
    parent.pack_start(button,False,False,0)
    return button


class Panel(Gtk.ApplicationWindow):
    def __init__(self,app):
        super().__init__(application=app)
        self.set_title('Desktop controls')
        self.set_name('rice-overlay')
        self.set_decorated(False)
        self.set_app_paintable(True)
        self.set_visual(self.get_screen().get_rgba_visual())
        GtkLayerShell.init_for_window(self)
        GtkLayerShell.set_namespace(self,'rice-controls')
        GtkLayerShell.set_layer(self,GtkLayerShell.Layer.OVERLAY)
        GtkLayerShell.set_exclusive_zone(self,-1)
        GtkLayerShell.set_keyboard_mode(self,GtkLayerShell.KeyboardMode.EXCLUSIVE)
        for edge in (GtkLayerShell.Edge.TOP,GtkLayerShell.Edge.BOTTOM,GtkLayerShell.Edge.LEFT,GtkLayerShell.Edge.RIGHT):
            GtkLayerShell.set_anchor(self,edge,True)
        # Leave the top strip uncovered so the bar stays clickable while a
        # panel is open (the power button needs three rapid clicks).
        GtkLayerShell.set_margin(self,GtkLayerShell.Edge.TOP,40)
        self.connect('key-press-event',self.key)
        self.connect('destroy',self.cleanup)
        self.generation=0
        self.closed=False
        self.shell=Gtk.EventBox()
        self.shell.set_visible_window(False)
        self.shell.connect('button-press-event',lambda *_: self.close_panel())
        self.add(self.shell)
        self.revealer=Gtk.Revealer()
        self.revealer.set_transition_type(Gtk.RevealerTransitionType.SLIDE_DOWN)
        self.revealer.set_transition_duration(200)
        self.revealer.set_valign(Gtk.Align.START)
        self.revealer.set_halign(Gtk.Align.END)
        self.shell.add(self.revealer)
        self.card=Gtk.EventBox()
        self.card.set_name('panel')
        self.card.set_visible_window(True)
        self.card.connect('button-press-event',lambda *_: True)
        self.card.set_valign(Gtk.Align.START)
        self.card.set_halign(Gtk.Align.END)
        self.card.set_margin_top(6)
        self.card.set_margin_start(10)
        self.card.set_margin_end(10)
        self.card.set_margin_bottom(12)
        self.card.set_size_request(380,-1)
        self.revealer.add(self.card)
        self.layout=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=14)
        self.layout.set_border_width(20)
        self.card.add(self.layout)
        self.header=Gtk.Box(spacing=10)
        self.layout.pack_start(self.header,False,False,0)
        self.header.pack_start(self.label('Displays','title'),True,True,0)
        self.spinner=Gtk.Spinner()
        self.header.pack_start(self.spinner,False,False,0)
        self.refresh=self.icon_button('view-refresh-symbolic','Refresh',self.load)
        self.header.pack_start(self.refresh,False,False,0)
        self.header.pack_start(self.icon_button('window-close-symbolic','Close',self.close_panel),False,False,0)
        self.feedback=self.label('', 'feedback')
        self.feedback.set_line_wrap(True)
        self.layout.pack_start(self.feedback,False,False,0)
        self.scroller=Gtk.ScrolledWindow()
        self.scroller.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
        self.scroller.set_propagate_natural_height(True)
        monitor=self.get_display().get_primary_monitor() or self.get_display().get_monitor(0)
        self.scroller.set_max_content_height(max(280,min(680,monitor.get_geometry().height-160)))
        self.layout.pack_start(self.scroller,True,True,0)
        self.body=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        self.scroller.add(self.body)
        self.footer=self.label('Esc to close', 'footer')
        self.layout.pack_start(self.footer,False,False,0)
        self.show_all()
        self.feedback.hide()
        self.load()
        GLib.idle_add(lambda: self.revealer.set_reveal_child(True))

    def cleanup(self,*_):
        self.closed=True

    def close_panel(self,*_):
        if getattr(self,'closing',False):return True
        self.closing=True
        self.revealer.set_reveal_child(False)
        GLib.timeout_add(205,lambda:(self.destroy(),False)[1])
        return True

    def key(self,widget,event):
        if event.keyval==Gdk.KEY_Escape: return self.close_panel()
        return False

    def label(self,text,css=None):
        return make_label(text,css)

    def icon(self,name,size=20):
        return make_icon(name,size)

    def icon_button(self,icon,tip,fn):
        return make_icon_button(icon,tip,fn)

    def section(self,title):
        return make_section(self.body,title)

    def row(self,parent,title,subtitle,icon,fn=None,selected=False,tail=None):
        return make_row(parent,title,subtitle,icon,fn,selected,tail)

    def work(self,fn,done=None):
        generation=self.generation
        self.body.set_sensitive(False);self.spinner.start();self.spinner.show()
        future=POOL.submit(fn)
        def complete(f):
            def deliver():
                if self.closed or generation!=self.generation:return False
                self.body.set_sensitive(True);self.spinner.stop();self.spinner.hide()
                try:result=f.result()
                except Exception as exc:
                    self.feedback.set_text(str(exc).splitlines()[0][:160]);self.feedback.show();return False
                self.feedback.hide()
                if done:done(result)
                else:self.load()
                return False
            GLib.idle_add(deliver)
        future.add_done_callback(complete)

    def load(self):
        self.generation+=1
        self.feedback.hide()
        self.work(display.display_data,done=self.render)

    def render(self,data):
        for child in self.body.get_children():child.destroy()
        self.fill(data)
        self.body.show_all()

    def fill(self,data):
        internal=data['internal']
        if internal:
            group=self.section('Laptop')
            self.row(group,internal.get('model') or internal['name'],
                     f"{internal['name']} · {internal['width']}×{internal['height']} · {internal['scale']}× scale",
                     'computer-symbolic')
        if not data['external']:
            self.row(self.body,'No external display','Connect HDMI, DisplayPort or USB-C','video-display-symbolic')
            return
        for monitor in data['external']:
            group=self.section(monitor.get('model') or monitor['name'])
            mirrored=bool(internal and str(monitor['mirrorOf']) in (str(internal['id']),internal['name']))
            current='Mirroring laptop' if mirrored else 'Extended desktop'
            self.row(group,monitor['name'],
                     f"{current} · {monitor['width']}×{monitor['height']} · {monitor['refreshRate']:.0f} Hz",
                     'video-display-symbolic')
            actions=Gtk.Box(spacing=6)
            actions.set_homogeneous(True)
            group.pack_start(actions,False,False,0)
            if internal:
                make_action_button(actions,'Mirror laptop',
                                   lambda name=monitor['name']:self.work(lambda:display.apply_layout(name,'mirror')),
                                   primary=mirrored)
            make_action_button(actions,'Extend right',
                               lambda name=monitor['name']:self.work(lambda:display.apply_layout(name,'extend')),
                               primary=not mirrored)


class App(Gtk.Application):
    """Running it again while the panel is open closes the panel."""
    def __init__(self):
        super().__init__(application_id='org.nestea.Displays',flags=Gio.ApplicationFlags.FLAGS_NONE)
        self.panel=None

    def do_startup(self):
        Gtk.Application.do_startup(self)
        Gtk.Settings.get_default().set_property('gtk-icon-theme-name','Adwaita')
        Gtk.Settings.get_default().set_property('gtk-application-prefer-dark-theme',True)
        css=Gtk.CssProvider();css.load_from_path(str(ROOT/'panels.css'))
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.theme_css=Gtk.CssProvider()
        self.theme_snapshot=None
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(),self.theme_css,Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION+1)
        self.refresh_theme()

    def refresh_theme(self):
        from themes import CONFIG, STATE, current, palette
        selection = current() if (CONFIG / 'theme').exists() else None
        try:
            p = json.loads((STATE / 'palette.json').read_text()) if selection else {}
        except (OSError, ValueError):
            p = palette(selection) if selection else {}
        snapshot = (selection, p)
        if snapshot != self.theme_snapshot:
            self.theme_snapshot = snapshot
            rgb = ','.join(str(int(p['background'][i:i+2],16)) for i in (1,3,5)) if p else '0,0,0'
            background = f"rgba({rgb},{max(float(p.get('opacity',1)),0.92)})"
            css = (f"* {{ color: {p['foreground']}; }} "
                   f"#panel {{ background: {background}; border-color: {p['border']}; }} "
                   f"button:hover, entry {{ background: {p['hover']}; }} "
                   f".section, .row-subtitle {{ color: {p['muted']}; }} "
                   f".primary, switch:checked, scale highlight {{ background: {p['accent']}; }} "
                   f".primary label {{ color: {p['accent_foreground']}; }} "
                   f".power-tile.danger:hover, .power-tile.danger:focus {{ background: rgba(224,82,82,0.30); }}") if selection else ""
            self.theme_css.load_from_data(css.encode())
        return True

    def do_activate(self):
        if self.panel:
            self.panel.close_panel()
            return
        self.panel=Panel(self)
        self.panel.present()


if __name__=='__main__':
    status=App().run(sys.argv)
    POOL.shutdown(wait=True)
    sys.exit(status)

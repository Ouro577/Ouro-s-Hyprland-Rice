"""Extra theme targets: VS Code colour theme + Claude Code light/dark. Pure render, then reload."""
import json
import os
import subprocess
from pathlib import Path

from colorlab import mix, oklch, to_oklch, readable

VSCODE_EXT = '.vscode/extensions/rice.rice-theme-1.0.0'
ANSI_NAMES = ['Black', 'Red', 'Green', 'Yellow', 'Blue', 'Magenta', 'Cyan', 'White']


def syntax(p):
    """Dedicated code palette: even OKLCH lightness, soft chroma, hues spaced around the accent.
    Always coloured (monochrome too) -- only chrome is grey there."""
    bg, fg, light = p['background'], p['foreground'], p['scheme'] == 'light'
    _, ac_c, ac_h = to_oklch(p['accent'])
    base = ac_h if ac_c > 0.04 else 285          # neutral accent -> violet-blue keyword
    L = 0.50 if light else 0.80
    C = 0.13 if light else 0.105

    def col(h, dl=0.0, dc=1.0, target=4.8):
        return readable(L + dl, C * dc, h % 360, bg, target, light)

    return dict(
        keyword=col(base, dc=1.15),
        func=col(250 if abs(base - 250) > 40 else 215),
        type=col(185, dl=0.02),
        string=col(140, dl=0.02 if not light else -0.02),
        number=col(55, dl=0.03),
        constant=col(30),
        tag=col(15, dc=1.1),
        comment=readable((0.62 if light else 0.58), 0.015, base, bg, 3.4 if light else 3.2, light),
        variable=fg,
        punct=mix(fg, bg, 0.38),
    )


def vscode_theme(p):
    bg, fg, ac, acfg, hv, bd, mu = (p[k] for k in ('background', 'foreground', 'accent', 'accent_foreground', 'hover', 'border', 'muted'))
    sf, soft, light = p['surface'], p['accent_soft'], p['scheme'] == 'light'
    chrome = mix(bg, fg, 0.025 if light else 0.0) if light else mix(bg, '#000000', 0.18)
    s = syntax(p)
    c = {
        'focusBorder': ac + '99', 'foreground': fg, 'descriptionForeground': mu, 'icon.foreground': mu,
        'widget.border': bd, 'widget.shadow': '#0000002a' if light else '#00000066',
        'selection.background': soft, 'textLink.foreground': ac, 'textLink.activeForeground': ac,
        'editor.background': bg, 'editor.foreground': fg,
        'editor.lineHighlightBackground': sf, 'editor.lineHighlightBorder': '#00000000',
        'editor.selectionBackground': soft, 'editor.inactiveSelectionBackground': hv,
        'editor.selectionHighlightBackground': soft + '88', 'editor.wordHighlightBackground': hv,
        'editor.findMatchBackground': p['warning'] + '55', 'editor.findMatchHighlightBackground': p['warning'] + '30',
        'editorCursor.foreground': ac, 'editorLineNumber.foreground': mix(mu, bg, 0.45),
        'editorLineNumber.activeForeground': fg, 'editorIndentGuide.background1': hv,
        'editorIndentGuide.activeBackground1': bd, 'editorWhitespace.foreground': hv,
        'editorBracketMatch.background': soft, 'editorBracketMatch.border': '#00000000',
        'editorGutter.addedBackground': p['success'], 'editorGutter.modifiedBackground': p['info'],
        'editorGutter.deletedBackground': p['danger'],
        'diffEditor.insertedLineBackground': p['diff_add'], 'diffEditor.removedLineBackground': p['diff_del'],
        'diffEditor.insertedTextBackground': p['diff_add_word'], 'diffEditor.removedTextBackground': p['diff_del_word'],
        'diffEditorGutter.insertedLineBackground': p['diff_add_word'], 'diffEditorGutter.removedLineBackground': p['diff_del_word'],
        'editorError.foreground': p['danger'], 'editorWarning.foreground': p['warning'], 'editorInfo.foreground': p['info'],
        'editorWidget.background': sf, 'editorWidget.border': bd, 'editorSuggestWidget.background': sf,
        'editorSuggestWidget.selectedBackground': soft, 'editorHoverWidget.background': sf,
        'activityBar.background': chrome, 'activityBar.foreground': fg, 'activityBar.inactiveForeground': mu,
        'activityBar.border': bd, 'activityBarBadge.background': ac, 'activityBarBadge.foreground': acfg,
        'activityBar.activeBorder': ac,
        'sideBar.background': chrome, 'sideBar.foreground': fg, 'sideBar.border': bd,
        'sideBarSectionHeader.background': chrome, 'sideBarSectionHeader.border': bd, 'sideBarTitle.foreground': mu,
        'list.activeSelectionBackground': soft, 'list.activeSelectionForeground': fg,
        'list.inactiveSelectionBackground': hv, 'list.hoverBackground': hv, 'list.focusOutline': '#00000000',
        'list.highlightForeground': ac,
        'titleBar.activeBackground': chrome, 'titleBar.activeForeground': fg, 'titleBar.inactiveBackground': chrome,
        'titleBar.inactiveForeground': mu, 'titleBar.border': bd,
        'tab.activeBackground': bg, 'tab.activeForeground': fg, 'tab.inactiveBackground': chrome,
        'tab.inactiveForeground': mu, 'tab.border': bd, 'tab.activeBorderTop': ac, 'tab.hoverBackground': hv,
        'editorGroupHeader.tabsBackground': chrome, 'editorGroupHeader.tabsBorder': bd, 'editorGroup.border': bd,
        'breadcrumb.background': bg, 'breadcrumb.foreground': mu,
        'panel.background': chrome, 'panel.border': bd, 'panelTitle.activeBorder': ac,
        'panelTitle.activeForeground': fg, 'panelTitle.inactiveForeground': mu,
        'statusBar.background': chrome, 'statusBar.foreground': mu, 'statusBar.border': bd,
        'statusBar.noFolderBackground': chrome, 'statusBar.debuggingBackground': ac, 'statusBar.debuggingForeground': acfg,
        'statusBarItem.remoteBackground': ac, 'statusBarItem.remoteForeground': acfg,
        'button.background': ac, 'button.foreground': acfg, 'button.hoverBackground': mix(ac, fg, 0.12),
        'button.secondaryBackground': hv, 'button.secondaryForeground': fg,
        'badge.background': ac, 'badge.foreground': acfg, 'progressBar.background': ac,
        'input.background': sf, 'input.border': bd, 'input.foreground': fg, 'input.placeholderForeground': mu,
        'inputOption.activeBackground': soft, 'inputOption.activeBorder': ac,
        'dropdown.background': sf, 'dropdown.border': bd, 'checkbox.background': sf, 'checkbox.border': bd,
        'quickInput.background': sf, 'quickInputList.focusBackground': soft,
        'menu.background': sf, 'menu.selectionBackground': soft, 'menu.border': bd,
        'scrollbarSlider.background': mu + '33', 'scrollbarSlider.hoverBackground': mu + '55',
        'scrollbarSlider.activeBackground': mu + '77', 'scrollbar.shadow': '#00000000',
        'gitDecoration.addedResourceForeground': p['success'], 'gitDecoration.untrackedResourceForeground': p['success'],
        'gitDecoration.modifiedResourceForeground': p['info'], 'gitDecoration.deletedResourceForeground': p['danger'],
        'gitDecoration.ignoredResourceForeground': mu, 'gitDecoration.conflictingResourceForeground': p['warning'],
        'terminal.background': bg, 'terminal.foreground': fg, 'terminalCursor.foreground': ac,
        'terminal.selectionBackground': soft,
        'notifications.background': sf, 'notifications.border': bd, 'notificationCenterHeader.background': sf,
    }
    for i, n in enumerate(ANSI_NAMES):
        c['terminal.ansi' + n] = p['ansi'][i]
        c['terminal.ansiBright' + n] = p['ansi'][i + 8]
    rule = lambda scope, color, style=None: dict(scope=scope, settings=dict(foreground=color, **({'fontStyle': style} if style else {})))
    tokens = [
        rule(['comment', 'punctuation.definition.comment'], s['comment'], 'italic'),
        rule(['keyword', 'storage', 'storage.type', 'storage.modifier', 'keyword.control'], s['keyword']),
        rule(['keyword.operator', 'punctuation'], s['punct']),
        rule(['string', 'string.quoted', 'string.template'], s['string']),
        rule(['constant.numeric', 'constant.language', 'constant.character'], s['number']),
        rule(['variable.other.constant', 'support.constant'], s['constant']),
        rule(['entity.name.function', 'support.function', 'meta.function-call'], s['func']),
        rule(['entity.name.type', 'entity.name.class', 'support.type', 'support.class', 'entity.other.inherited-class'], s['type']),
        rule(['entity.name.tag'], s['tag']),
        rule(['entity.other.attribute-name'], s['number']),
        rule(['variable', 'variable.other', 'meta.definition.variable'], s['variable']),
        rule(['variable.parameter'], mix(fg, s['number'], 0.35)),
        rule(['markup.heading', 'entity.name.section'], ac, 'bold'),
        rule(['markup.inserted'], p['success']), rule(['markup.deleted'], p['danger']),
        rule(['markup.changed'], p['info']), rule(['markup.italic'], fg, 'italic'), rule(['markup.bold'], fg, 'bold'),
        # --- per-language touches ---
        # Rust: macros, lifetimes, attributes, self
        rule(['entity.name.function.macro.rust', 'support.macro.rust'], s['constant']),
        rule(['entity.name.type.lifetime.rust', 'storage.modifier.lifetime.rust', 'punctuation.definition.lifetime.rust'], s['tag'], 'italic'),
        rule(['meta.attribute.rust', 'punctuation.definition.attribute.rust'], s['comment']),
        rule(['variable.language.self.rust', 'variable.language.self'], s['keyword'], 'italic'),
        # Python: decorators, self/cls, f-string braces, dunders
        rule(['entity.name.function.decorator.python', 'meta.function.decorator.python', 'punctuation.definition.decorator.python'], s['constant']),
        rule(['variable.parameter.function.language.special.self.python', 'variable.language.special.self.python', 'variable.parameter.function.language.special.cls.python'], s['keyword'], 'italic'),
        rule(['constant.character.format.placeholder.other.python', 'meta.fstring.python constant.character.format'], s['number']),
        rule(['support.function.magic.python', 'support.variable.magic.python'], s['type']),
        # JS / TS / JSX: this, JSX tags vs components, template ${}
        rule(['variable.language.this.js', 'variable.language.this.ts', 'variable.language.this'], s['keyword'], 'italic'),
        rule(['entity.name.tag.js', 'entity.name.tag.tsx', 'entity.name.tag.jsx'], s['tag']),
        rule(['support.class.component.js', 'support.class.component.tsx', 'entity.name.tag.component'], s['type']),
        rule(['punctuation.definition.template-expression.begin', 'punctuation.definition.template-expression.end'], s['keyword']),
        # HTML / CSS
        rule(['entity.name.tag.html', 'entity.name.tag.css'], s['tag']),
        rule(['support.type.property-name.css', 'support.type.property-name'], s['func']),
        rule(['support.constant.property-value.css', 'keyword.other.unit'], s['number']),
        rule(['entity.other.attribute-name.class.css', 'entity.other.attribute-name.id.css'], s['type']),
        rule(['support.type.property-name.json', 'support.type.property-name.json.comments'], s['func']),
        # Shell / config
        rule(['variable.other.normal.shell', 'punctuation.definition.variable.shell'], s['type']),
        rule(['support.function.builtin.shell'], s['func']),
        rule(['keyword.key.toml', 'support.type.property-name.toml', 'entity.name.tag.yaml'], s['func']),
        rule(['entity.name.section.group-title.ini', 'entity.other.attribute-name.table.toml'], s['keyword'], 'bold'),
        # Lua / Go / C
        rule(['variable.language.self.lua'], s['keyword'], 'italic'),
        rule(['entity.name.package.go', 'entity.name.namespace'], s['type']),
        rule(['keyword.control.directive', 'meta.preprocessor', 'punctuation.definition.directive'], s['constant']),
        # Markdown
        rule(['markup.inline.raw', 'markup.fenced_code.block'], s['string']),
        rule(['markup.underline.link', 'string.other.link'], ac),
        rule(['markup.quote'], p['muted'], 'italic'),
    ]
    semantic = {
        'namespace': s['type'], 'type': s['type'], 'class': s['type'], 'enum': s['type'], 'interface': s['type'],
        'struct': s['type'], 'typeParameter': {'foreground': s['type'], 'italic': True},
        'enumMember': s['constant'], 'function': s['func'], 'method': s['func'], 'macro': s['constant'],
        'variable.readonly': s['constant'], 'parameter': mix(fg, s['number'], 0.35), 'property': fg,
        'decorator': s['constant'], 'lifetime': {'foreground': s['tag'], 'italic': True},
        'selfKeyword': {'foreground': s['keyword'], 'italic': True}, '*.mutable': {'underline': True},
        'builtinType': s['keyword'], 'formatSpecifier': s['number'],
    }
    return dict(name='Rice', type=p['scheme'], colors=c, tokenColors=tokens, semanticHighlighting=True, semanticTokenColors=semantic)


def hypr_borders(p):
    ac, bd = p['accent'][1:], p['border'][1:]
    return ('-- Written by rice-theme; edits are overwritten.\n'
            'hl.config({ general = {\n'
            f'    ["col.active_border"] = {{ colors={{ "rgba({ac}ee)", "rgba({ac}55)" }}, angle=45 }},\n'
            f'    ["col.inactive_border"] = "rgba({bd}88)",\n'
            '} })\n')


def lock_colors(p):
    # The wallpaper is dimmed on the lock screen, so text is always the light end.
    dark = p['scheme'] != 'light'
    fg, bg = (p['foreground'], p['background']) if dark else (p['background'], p['foreground'])
    soft = mix(fg, bg, 0.25)
    c = dict(lock_fg=fg + 'f2', lock_soft=soft + 'ff', lock_glass=bg + '8c', lock_edge=fg + '26',
             lock_accent=p['accent'] + 'ff', lock_danger=p['danger'] + 'ff')
    return '# Written by rice-theme; edits are overwritten.\n' + ''.join(
        f'${k} = rgba({v[1:]})\n' for k, v in c.items())


def render(p, home):
    ext = home / VSCODE_EXT
    pkg = dict(name='rice-theme', displayName='Rice', publisher='rice', version='1.0.0',
               engines=dict(vscode='^1.70.0'), categories=['Themes'],
               contributes=dict(themes=[dict(label='Rice', uiTheme='vs' if p['scheme'] == 'light' else 'vs-dark',
                                             path='./themes/rice.json')]))
    files = {
        home / '.config/rice/borders.lua': hypr_borders(p),
        home / '.config/rice/lock-colors.conf': lock_colors(p),
    }
    if (home / '.vscode/extensions').is_dir():
        files.update({
            ext / 'package.json': json.dumps(pkg, indent=2) + '\n',
            ext / 'themes/rice.json': json.dumps(vscode_theme(p), indent=2) + '\n',
        })
    return files


def reload(p, home):
    """Hyprland borders, then Claude Code light/dark (its own diff colours then suit the background)."""
    try:
        shown = subprocess.run(['hyprctl', 'getoption', 'general:col.active_border'],
                               capture_output=True, text=True, timeout=3).stdout
        if p['accent'][1:].lower() not in shown.lower():
            subprocess.run(['hyprctl', 'reload'], capture_output=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        pass
    path = home / '.claude.json'
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError):
        return
    want = 'light' if p['scheme'] == 'light' else 'dark'
    if data.get('theme') == want:
        return
    data['theme'] = want
    tmp = path.with_name(path.name + f'.{os.getpid()}.tmp')
    tmp.write_text(json.dumps(data, indent=2))
    os.replace(tmp, path)

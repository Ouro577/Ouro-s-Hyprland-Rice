#!/bin/sh
# Explicit one-time privileged setup; ordinary rice installs remain unprivileged.
set -eu
source_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
install -D -o root -g root -m 0755 "$source_dir/helper" /usr/local/libexec/rice-power-patterns
install -D -o root -g root -m 0644 "$source_dir/org.nestea.rice.power-patterns.policy" /usr/share/polkit-1/actions/org.nestea.rice.power-patterns.policy
install -D -o root -g root -m 0644 "$source_dir/00-rice-power-patterns.rules" /etc/polkit-1/rules.d/00-rice-power-patterns.rules

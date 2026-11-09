PREFIX ?= /usr
BINDIR = $(PREFIX)/bin
DATADIR = $(PREFIX)/share
LIBDIR = $(PREFIX)/lib
SYSCONFDIR ?= /etc

.PHONY: build install uninstall

TARGET_DIR = $(or $(CARGO_TARGET_DIR),target)

build:
	cargo build --release

install:
	install -Dm755 $(TARGET_DIR)/release/nebulawm $(DESTDIR)$(BINDIR)/nebulawm
	install -Dm755 resources/nebulawm-session $(DESTDIR)$(BINDIR)/nebulawm-session
	install -Dm644 resources/nebulawm.desktop $(DESTDIR)$(DATADIR)/wayland-sessions/nebulawm.desktop
	install -Dm644 resources/nebulawm-settings.desktop $(DESTDIR)$(DATADIR)/applications/nebulawm-settings.desktop
	install -Dm644 resources/nebulawm-portals.conf $(DESTDIR)$(DATADIR)/xdg-desktop-portal/nebulawm-portals.conf
	install -Dm644 resources/nebulawm.service $(DESTDIR)$(LIBDIR)/systemd/user/nebulawm.service
	install -Dm644 resources/nebulawm-shutdown.target $(DESTDIR)$(LIBDIR)/systemd/user/nebulawm-shutdown.target
	rm -f $(DESTDIR)$(SYSCONFDIR)/nebulawm/config.toml
	install -Dm644 config.reference.toml $(DESTDIR)$(SYSCONFDIR)/nebulawm/config.reference.toml
	for f in extras/wallpapers/*.glsl extras/wallpapers/*/*.glsl; do \
		[ -e "$$f" ] || continue; \
		rel=$${f#extras/wallpapers/}; \
		install -Dm644 "$$f" "$(DESTDIR)$(DATADIR)/nebulawm/wallpapers/$$rel"; \
	done

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/nebulawm
	rm -f $(DESTDIR)$(BINDIR)/nebulawm-session
	rm -f $(DESTDIR)$(DATADIR)/wayland-sessions/nebulawm.desktop
	rm -f $(DESTDIR)$(DATADIR)/applications/nebulawm-settings.desktop
	rm -f $(DESTDIR)$(DATADIR)/xdg-desktop-portal/nebulawm-portals.conf
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/nebulawm.service
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/nebulawm-shutdown.target
	rm -rf $(DESTDIR)$(DATADIR)/nebulawm
	rm -rf $(DESTDIR)$(SYSCONFDIR)/nebulawm

################################################################################
#
# ts201-web
#
################################################################################

TS201_WEB_VERSION = 0.1.0
TS201_WEB_SITE = $(BR2_EXTERNAL_TS201_PATH)/web
TS201_WEB_SITE_METHOD = local
# Do not copy the output of a cargo run on the host into the build.
TS201_WEB_OVERRIDE_SRCDIR_RSYNC_EXCLUSIONS = --exclude target

# The fallback address, from the environment of build.sh.
TS201_WEB_CARGO_ENV = \
	TS201_FALLBACK_ADDRESS="$(TS201_FALLBACK_ADDRESS)" \
	TS201_FALLBACK_GATEWAY="$(TS201_FALLBACK_GATEWAY)" \
	TS201_FALLBACK_DNS="$(TS201_FALLBACK_DNS)"

$(eval $(cargo-package))

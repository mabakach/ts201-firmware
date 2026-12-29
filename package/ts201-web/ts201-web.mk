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

$(eval $(cargo-package))

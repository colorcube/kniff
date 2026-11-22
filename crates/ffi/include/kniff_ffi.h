// C ABI of the kniff Rust core (crates/ffi). Hand-written; keep in sync with src/lib.rs.
// Strings returned by these functions are owned by the caller: release with kniff_string_free.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void kniff_string_free(char *s);

/* i18n: translation in the user's UI language (domain: "image", "common", ...) */
char *kniff_tr(const char *domain, const char *msgid);
char *kniff_language(const char *domain);

/* image: presets & service menu (JSON) */
char *kniff_image_presets_json(void);
char *kniff_image_default_presets_json(void);
char *kniff_image_groups_json(void);
int32_t kniff_image_save_presets_json(const char *json, char **error);
int32_t kniff_image_reset_presets(char **error);
void kniff_image_refresh_servicemenu(void);
/* metadata of one image for display (JSON, see src/lib.rs) */
char *kniff_image_metadata_json(const char *path);

/* jobs: callbacks are invoked from worker threads */
typedef struct KniffJob KniffJob;
enum { KNIFF_WRITTEN = 0, KNIFF_SKIPPED = 1, KNIFF_FAILED = 2 };
/* output: written file or NULL; message: translated reason for skipped/failed, or NULL */
typedef void (*KniffProgressFn)(void *ctx, size_t done, size_t total, int32_t status, const char *input, const char *output,
                                const char *message);
typedef void (*KniffFinishedFn)(void *ctx);

KniffJob *kniff_image_job_start(const char *preset_json, const char *const *files, size_t count,
                                KniffProgressFn progress, KniffFinishedFn finished, void *ctx);
void kniff_job_cancel(KniffJob *job);
/* waits, frees the job, returns a JSON summary */
char *kniff_job_finish(KniffJob *job);

#ifdef __cplusplus
}
#endif

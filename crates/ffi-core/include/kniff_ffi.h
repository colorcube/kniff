// C ABI of the kniff Rust core. Hand-written; keep in sync with crates/ffi-*/src/lib.rs.
// Every tool links its own static library (libkniff_ffi_image.a, libkniff_ffi_video.a); the
// shared functions (strings, i18n, jobs) are in each of them.
// Strings returned by these functions are owned by the caller: release with kniff_string_free.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---- shared (crates/ffi-core) -------------------------------------------------------------- */

void kniff_string_free(char *s);

/* i18n: translation in the user's UI language (domain: "image", "video", "common") */
char *kniff_tr(const char *domain, const char *msgid);
char *kniff_language(const char *domain);

/* jobs: callbacks are invoked from worker threads */
typedef struct KniffJob KniffJob;
enum { KNIFF_WRITTEN = 0, KNIFF_SKIPPED = 1, KNIFF_FAILED = 2 };
/* output: written file or NULL; message: translated reason for skipped/failed, or NULL */
typedef void (*KniffProgressFn)(void *ctx, size_t done, size_t total, int32_t status, const char *input, const char *output,
                                const char *message);
/* overall progress 0..1 including progress within a file (sequential tools only) */
typedef void (*KniffFractionFn)(void *ctx, double fraction);
typedef void (*KniffFinishedFn)(void *ctx);
/* every tool's job entry point has this signature; fraction may be NULL */
typedef KniffJob *(*KniffJobStartFn)(const char *preset_json, const char *const *files, size_t count, KniffProgressFn progress,
                                     KniffFractionFn fraction, KniffFinishedFn finished, void *ctx);

void kniff_job_cancel(KniffJob *job);
/* waits, frees the job, returns a JSON summary */
char *kniff_job_finish(KniffJob *job);

/* ---- image (crates/ffi-image) ------------------------------------------------------------- */

char *kniff_image_presets_json(void);
char *kniff_image_default_presets_json(void);
char *kniff_image_groups_json(void);
int32_t kniff_image_save_presets_json(const char *json, char **error);
int32_t kniff_image_reset_presets(char **error);
void kniff_image_refresh_servicemenu(void);
/* metadata of one image for display (JSON, see src/lib.rs) */
char *kniff_image_metadata_json(const char *path);
KniffJob *kniff_image_job_start(const char *preset_json, const char *const *files, size_t count, KniffProgressFn progress,
                                KniffFractionFn fraction, KniffFinishedFn finished, void *ctx);

/* ---- video (crates/ffi-video) ------------------------------------------------------------- */

char *kniff_video_presets_json(void);
char *kniff_video_default_presets_json(void);
char *kniff_video_groups_json(void);
int32_t kniff_video_save_presets_json(const char *json, char **error);
int32_t kniff_video_reset_presets(char **error);
void kniff_video_refresh_servicemenu(void);
int32_t kniff_video_ffmpeg_available(void);
KniffJob *kniff_video_job_start(const char *preset_json, const char *const *files, size_t count, KniffProgressFn progress,
                                KniffFractionFn fraction, KniffFinishedFn finished, void *ctx);

/* ---- pdf (crates/ffi-pdf) ----------------------------------------------------------------- */

char *kniff_pdf_presets_json(void);
char *kniff_pdf_default_presets_json(void);
char *kniff_pdf_groups_json(void);
int32_t kniff_pdf_save_presets_json(const char *json, char **error);
int32_t kniff_pdf_reset_presets(char **error);
void kniff_pdf_refresh_servicemenu(void);
/* merging combines all files into one; everything else is one PDF after another */
KniffJob *kniff_pdf_job_start(const char *preset_json, const char *const *files, size_t count, KniffProgressFn progress,
                              KniffFractionFn fraction, KniffFinishedFn finished, void *ctx);

#ifdef __cplusplus
}
#endif

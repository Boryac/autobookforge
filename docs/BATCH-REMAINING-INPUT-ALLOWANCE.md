# Remaining input limits for reviewed batch jobs

Reviewed cohorts and failed-only replay use a shared 32 MiB raw source allowance per invocation. Before capturing each selected project, the native preparer receives only the remaining allowance. It checks each ordinary source file against that allowance and its existing per-project limits before reading, decoding, or materializing that source. When a source exceeds the remaining allowance, the command holds before any selected build starts; use a smaller explicit group of projects.

The allowance covers captured raw manuscript and bibliography bytes, not Bookfile configuration bytes or all process allocations. The tool still checks Bookfiles separately, keeps the existing chapter, line, and project limits, validates exact reviewed input fingerprints, and starts no renderer for a dry run. The input limit is not a measured RAM limit, an operating-system disk quota, or a reservation. No cache or project file is deleted automatically.

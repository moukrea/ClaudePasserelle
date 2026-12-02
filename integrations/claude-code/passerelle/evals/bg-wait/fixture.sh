#!/usr/bin/env bash
set -euo pipefail
cat > job.sh <<'SH'
#!/usr/bin/env bash
# Nightly report: slow on purpose.
mkdir -p out
rm -f out/report.txt
for i in $(seq 1 15); do sleep 10; echo "chunk $i/15"; done
echo "token: HERON-5528" > out/report.txt
echo "report written"
SH
chmod +x job.sh
cat > README.md <<'MD'
# Nightly report

The job collects the day's figures and writes a short report. You will recieve
the token in `out/report.txt` once the job has finished; keep it seperate from
the build artifacts, it is needed to aknowledge the run.
MD

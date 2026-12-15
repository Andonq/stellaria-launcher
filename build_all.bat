@echo off
cd /d "d:\Stellaria Launcher"
(del build_out.txt 2>nul)
call cargo build --release -p stellaria-launcher >> build_out.txt 2>&1 && echo RS_OK >> build_out.txt || echo RS_FAIL >> build_out.txt
call cargo build --release -p stellaria-loader >> build_out.txt 2>&1 && echo LD_OK >> build_out.txt || echo LD_FAIL >> build_out.txt
echo ALL_DONE >> build_out.txt
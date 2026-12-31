@echo off
title Exceptional Folder Merger
cd /d "%~dp0"

echo Building and starting Exceptional Folder Merger...
cargo run --release
if %errorlevel% neq 0 (
    echo.
    echo Application exited with an error.
    pause
)

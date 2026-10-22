@echo off
chcp 65001 > nul

echo ===================================================
echo   Leo IncForge [Portable Mode]
echo ===================================================
echo.

set "EXE_PATH=src\Leo.IncForge.App\bin\x64\Debug\net10.0-windows10.0.26100.0\win-x64\Leo.IncForge.App.exe"

if exist "%EXE_PATH%" (
    echo [OK] Found compiled assembly.
    echo Starting application...
    start "" "%EXE_PATH%"
) else (
    echo [INFO] Assembly not found. Compiling and starting...
    dotnet run --project src\Leo.IncForge.App\Leo.IncForge.App.csproj -c Debug -p:Platform=x64 --launch-profile "Leo.IncForge.App (Unpackaged)"
)

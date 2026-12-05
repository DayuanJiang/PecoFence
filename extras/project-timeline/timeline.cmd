:: <pecofence.type>streamable</pecofence.type>
:: <pecofence.theme>notify</pecofence.theme>
:: <pecofence.size>notify</pecofence.size>
:: <pecofence.footer>hidden</pecofence.footer>
@echo off
set "PECOFENCE_TIMELINE_DATA=%~dp0data"
"%~dp0target\release\pecofence-project-timeline.exe"

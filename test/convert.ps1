Push-Location $PSScriptRoot

(Get-Content ../template/template.typ -Raw) -replace [regex]::Escape('#let template(body) = {'),
"#let template(body) = {`n  set document(date: none)" `
	> ./template.typ

Get-ChildItem *.ipynb | ForEach-Object {
	cargo run -- $_.FullName
	typst c "$($_.DirectoryName)/$($_.BaseName).typ"
}

Pop-Location

Push-Location $PSScriptRoot

Get-ChildItem *.typ -e base.typ | ForEach-Object {
    "#import `"$($_.Name)`": *", (Get-Content ./base.typ) | typst c - "./out/$($_.BaseName).png"
}
oxipng ./out/*.png -o max

Pop-Location

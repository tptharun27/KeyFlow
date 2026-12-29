$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
Add-Type -AssemblyName System.Drawing
$image=[Drawing.Image]::FromFile("$PWD\assets\logo.png")
$ico=[IO.BinaryWriter]::new([IO.File]::Create("$PWD\assets\app.ico"))
$sizes=@(256,64,48,32,16)
$ico.Write([uint16]0)
$ico.Write([uint16]1)
$ico.Write([uint16]$sizes.Count)
$offset=6+16*$sizes.Count
$images=@()
foreach ($size in $sizes) {
  $bitmap=[Drawing.Bitmap]::new($image,$size,$size)
  $stream=[IO.MemoryStream]::new()
  $bitmap.Save($stream,[Drawing.Imaging.ImageFormat]::Png)
  if ($size -eq 256) {[IO.File]::WriteAllBytes("$PWD\assets\mark.png",$stream.ToArray())}
  $ico.Write([byte]($size%256))
  $ico.Write([byte]($size%256))
  $ico.Write([uint16]0)
  $ico.Write([uint16]1)
  $ico.Write([uint16]32)
  $ico.Write([int]$stream.Length)
  $ico.Write([int]$offset)
  $offset+=$stream.Length
  $images+=,$stream.ToArray()
  $bitmap.Dispose()
  $stream.Dispose()
}
foreach($img in $images){$ico.Write([byte[]]$img)}
$ico.Dispose()
$image.Dispose()

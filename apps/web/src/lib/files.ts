export const PICTURES = 'image/png,image/jpeg,image/gif,image/webp,image/avif'

/** Asks for files. Never answers if the person changes their mind in a browser without `cancel`. */
export function chooseFiles(accept: string, multiple = false): Promise<File[]> {
  return new Promise((done) => {
    const input = document.createElement('input')
    input.type = 'file'
    input.accept = accept
    input.multiple = multiple
    input.onchange = () => done([...(input.files ?? [])])
    input.oncancel = () => done([])
    input.click()
  })
}

/** The server answers with a file, so the page stays where it is. */
export function openDownload(address: string) {
  const link = document.createElement('a')
  link.href = address
  link.download = ''
  link.click()
}

export function download(name: string, data: Blob) {
  const link = document.createElement('a')
  link.href = URL.createObjectURL(data)
  link.download = name
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
}

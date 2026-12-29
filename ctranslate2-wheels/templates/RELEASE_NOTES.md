CTranslate2 {upstream} for the Form apps that translate and recognise speech, as Python wheels without Intel's libraries.

The project's own wheels for 64-bit Intel and AMD computers hold Intel's Math Kernel Library, and on Windows and Intel Macs Intel's OpenMP library, both under licences of Intel's own. These are built from the same unchanged source with oneDNN (Apache-2.0) in their place. Macs with Apple silicon need no other build: the project's own wheel has nothing of Intel's.

- One wheel per system for Python {python}: {platforms}.
- Each was installed over the project's own wheel on its system, translated two sentences and recognised a recording before it was published.
- `requirements-ctranslate2.txt` has the lines an app puts into its requirements, each with its SHA-256.
- `ctranslate2-licence.json` is the record of every file. `SHA256SUMS` covers every asset. The licences are inside each wheel.

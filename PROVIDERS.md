# weathrz data providers

How to use different providers & how to impl them

## Using Providers
There are currently 2 available providers which are
- OpenMeteo (default)
- MetOffice

Currently the only way to change the provider is done via the config

### OpenMeteo Provider
By default Open Meteo is used, to change the provider you must have a config

If you want to force the use of this provider add to your config
```
[provider.OpenMeteo]
```


### [MetOffice](https://www.metoffice.gov.uk) Provider
This is the [UK Government Met Office](https://www.metoffice.gov.uk) weather provider
#### Getting your API key
[https://login.auth.metoffice.cloud/](https://login.auth.metoffice.cloud/)

#### Enabling
To enable simply add to your config once you have your API Key
```
[provider.MetOffice]
# Met Office API key
api_key = "YOUR MET OFFICE API KEY"
```
The key can also come from the `MET_OFFICE_API_KEY` environment variable, which wins over the config.

## Supplementary Providers
Currently there is 1 Sup-provider which is the US Government Astronomical Applications Department

These types of providers are meant to be small & supplement other providers' data when it is missing something. For example, the MetOffice provider has no astronomical data, so it makes another request to get it

## Guide: Adding providers

A provider is one function that asks a weather service and answers with a `WeatherData`
(`src/weather.blood`).

### Creating the provider
#### Where to place your provider
`src/weather/provider/<name>.blood`, in `namespace weathrz.weather`, with its tests beside it in
`<name>_tests.blood`.

#### Must Haves
- A function like `fetch_open_meteo` in `open_meteo.blood`: it takes the location and the units,
  asks through `weathrz.http.Http`, and returns a `WeatherData` or fails with a `NetworkError` or a
  `WeatherError`. It never panics: bad data is a failure like any other.
- Tests that read a saved answer through `weathrz.http.Http.Canned`, without the network.

### Making the primary provider useful
1. Add its name to the `Provider` enum in `src/weather.blood`.
2. Accept the name under `[provider]` in `read_provider` in `src/config.blood`.
3. Call your function in `fetch_current` in `src/weather/client.blood`.
4. Give its saved readings a file name in `weather_file` in `src/cache.blood`.

`blood check` reports the places in 3 and 4 until the new name is handled there.

#### Provider Configs
There is no fixed format for a provider's config, only the fields it expects. `MetOfficeConfig` and
`read_met_office` in `src/config.blood` are an example. When something the provider cannot do
without is missing, say so before the scene starts, as `src/main.blood` does for a missing Met Office
key. Never put a key in a message or in a program's arguments.

### Making the supplementary provider useful
Currently supplementary providers are ad-hoc: the Met Office provider calls `fetch_sun_and_moon` in
`src/weather/provider/aad.blood` itself.

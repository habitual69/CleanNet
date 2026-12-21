// Harmless stand-ins served instead of a blocked resource, the equivalent of
// AdGuard's `$redirect` resources. A page that expects an ad or analytics
// script to exist gets a script that does nothing (or a minimal API stub)
// instead of a network error, so players, checkouts and layouts keep working.

pub struct Resource {
    pub content_type: &'static str,
    pub body: &'static [u8],
}

const GIF_1X1: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
];

// 1x1 transparent PNG; browsers scale it for the 2x2 / 32x32 names.
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0b, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x60, 0x00, 0x02, 0x00,
    0x00, 0x05, 0x00, 0x01, 0x7a, 0x5e, 0xab, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
    0xae, 0x42, 0x60, 0x82,
];

const NOOP_JS: &str = "(function(){'use strict';})();";

const ADSBYGOOGLE: &str = r#"(function(){'use strict';
var w=window,p=function(){};
var a=w.adsbygoogle;if(!a||!a.loaded){a={loaded:true,push:function(){}};
try{Object.defineProperty(w,'adsbygoogle',{configurable:true,get:function(){return a},set:function(){}});}catch(e){w.adsbygoogle=a;}}
document.querySelectorAll('ins.adsbygoogle').forEach(function(i){i.setAttribute('data-adsbygoogle-status','done');i.style.setProperty('display','none','important');});
})();"#;

const GOOGLE_ANALYTICS: &str = r#"(function(){'use strict';
var noop=function(){},w=window;
var tracker={get:noop,set:noop,send:noop};
var ga=function(){var a=arguments,l=a.length;if(l===0)return;var last=a[l-1];
if(last&&typeof last==='object'&&typeof last.hitCallback==='function'){try{last.hitCallback()}catch(e){}}
if(typeof a[0]==='function'){try{a[0](tracker)}catch(e){}}};
ga.create=function(){return tracker};ga.getByName=function(){return tracker};ga.getAll=function(){return [tracker]};
ga.remove=noop;ga.loaded=true;
var name=w.GoogleAnalyticsObject||'ga';var q=w[name]&&w[name].q;w[name]=ga;
if(Array.isArray(q)){q.forEach(function(args){try{ga.apply(null,args)}catch(e){}});}
var dl=w.dataLayer;if(dl&&typeof dl.push==='function'){var push=dl.push;dl.push=function(o){if(o&&typeof o.eventCallback==='function'){setTimeout(o.eventCallback,1)}return push.apply(this,arguments)};}
w._gaq=w._gaq||{push:noop};
})();"#;

const GPT: &str = r#"(function(){'use strict';
var noop=function(){},self=function(){return this};
var slot={addService:self,clearCategoryExclusions:self,clearTargeting:self,defineSizeMapping:self,get:function(){return null},getAdUnitPath:function(){return ''},getAttributeKeys:function(){return []},getCategoryExclusions:function(){return []},getDomId:function(){return ''},getResponseInformation:function(){return null},getSlotElementId:function(){return ''},getSlotId:function(){return this},getTargeting:function(){return []},getTargetingKeys:function(){return []},set:self,setCategoryExclusion:self,setClickUrl:self,setCollapseEmptyDiv:self,setConfig:self,setTargeting:self,updateTargetingFromMap:self};
var pubads={addEventListener:self,removeEventListener:self,clear:noop,clearCategoryExclusions:self,clearTagForChildDirectedTreatment:self,clearTargeting:self,collapseEmptyDivs:noop,defineOutOfPagePassback:function(){return slot},definePassback:function(){return slot},disableInitialLoad:noop,display:noop,enableAsyncRendering:noop,enableLazyLoad:noop,enableSingleRequest:noop,enableSyncRendering:noop,enableVideoAds:noop,get:function(){return null},getAttributeKeys:function(){return []},getTargeting:function(){return []},getTargetingKeys:function(){return []},getSlots:function(){return []},isInitialLoadDisabled:function(){return true},refresh:noop,set:self,setCategoryExclusion:self,setCentering:noop,setCookieOptions:self,setForceSafeFrame:self,setLocation:self,setPrivacySettings:self,setPublisherProvidedId:self,setRequestNonPersonalizedAds:self,setSafeFrameConfig:self,setTagForChildDirectedTreatment:self,setTargeting:self,setVideoContent:self,updateCorrelator:noop};
var companion={addEventListener:self,removeEventListener:self,enableSyncLoading:noop,setRefreshUnfilledSlots:noop};
var content={addEventListener:self,removeEventListener:self,setContent:noop};
var gt=window.googletag||{};var cmd=gt.cmd||[];
gt.apiReady=true;gt.pubadsReady=true;gt.cmd=[];gt.cmd.push=function(f){try{f()}catch(e){}return 1};
gt.companionAds=function(){return companion};gt.content=function(){return content};gt.defineOutOfPageSlot=function(){return slot};gt.defineSlot=function(){return slot};gt.destroySlots=noop;gt.disablePublisherConsole=noop;gt.display=noop;gt.enableServices=noop;gt.getVersion=function(){return ''};gt.pubads=function(){return pubads};gt.setAdIframeTitle=noop;gt.setConfig=noop;gt.sizeMapping=function(){return {addSize:self,build:function(){return null}}};
window.googletag=gt;
while(cmd.length){try{cmd.shift()()}catch(e){}}
})();"#;

const IMA3: &str = r#"(function(){'use strict';
if(window.google&&window.google.ima&&window.google.ima.__cn)return;
var noop=function(){};
function Ev(type){this.type=type}Ev.prototype.getAd=function(){return null};Ev.prototype.getAdData=function(){return {}};
var AdEvent={Type:{ALL_ADS_COMPLETED:'allAdsCompleted',CONTENT_PAUSE_REQUESTED:'contentPauseRequested',CONTENT_RESUME_REQUESTED:'contentResumeRequested',LOADED:'loaded',STARTED:'start',COMPLETE:'complete',SKIPPED:'skip',CLICK:'click',AD_BREAK_READY:'adBreakReady',LOG:'log'}};
var AdErrorEvent={Type:{AD_ERROR:'adError'}};
function Target(){this.l={}}
Target.prototype.addEventListener=function(t,f){(Array.isArray(t)?t:[t]).forEach(function(x){(this.l[x]=this.l[x]||[]).push(f)},this)};
Target.prototype.removeEventListener=function(t,f){(Array.isArray(t)?t:[t]).forEach(function(x){this.l[x]=(this.l[x]||[]).filter(function(g){return g!==f})},this)};
Target.prototype._fire=function(t){var e=new Ev(t);(this.l[t]||[]).slice().forEach(function(f){try{f(e)}catch(_){}})};
function AdsManager(){Target.call(this);this.volume=1}
AdsManager.prototype=Object.create(Target.prototype);
['collapse','configureAdsRenderingSettings','discardAdBreak','expand','focus','pause','resume','setVolume','skip','updateAdsRenderingSettings','resize'].forEach(function(m){AdsManager.prototype[m]=noop});
AdsManager.prototype.init=noop;AdsManager.prototype.destroy=noop;AdsManager.prototype.getCuePoints=function(){return []};AdsManager.prototype.getRemainingTime=function(){return 0};AdsManager.prototype.getVolume=function(){return this.volume};AdsManager.prototype.isCustomClickTrackingUsed=function(){return false};AdsManager.prototype.isCustomPlaybackUsed=function(){return false};
AdsManager.prototype.start=function(){var m=this;setTimeout(function(){m._fire(AdEvent.Type.CONTENT_RESUME_REQUESTED);m._fire(AdEvent.Type.ALL_ADS_COMPLETED)},0)};
function AdsManagerLoadedEvent(){this.type='adsManagerLoaded'}AdsManagerLoadedEvent.Type={ADS_MANAGER_LOADED:'adsManagerLoaded'};
AdsManagerLoadedEvent.prototype.getAdsManager=function(){return new AdsManager()};AdsManagerLoadedEvent.prototype.getUserRequestContext=function(){return {}};
function AdsLoader(){Target.call(this)}AdsLoader.prototype=Object.create(Target.prototype);
AdsLoader.prototype.contentComplete=noop;AdsLoader.prototype.destroy=noop;AdsLoader.prototype.getSettings=function(){return settings};
AdsLoader.prototype.requestAds=function(){var t=this;setTimeout(function(){var e=new AdsManagerLoadedEvent();(t.l['adsManagerLoaded']||[]).slice().forEach(function(f){try{f(e)}catch(_){}})},0)};
function AdDisplayContainer(){}AdDisplayContainer.prototype.initialize=noop;AdDisplayContainer.prototype.destroy=noop;
function AdsRequest(){}AdsRequest.prototype.setAdWillAutoPlay=noop;AdsRequest.prototype.setAdWillPlayMuted=noop;AdsRequest.prototype.setContinuousPlayback=noop;
function AdsRenderingSettings(){}
var settings={getCompanionBackfill:noop,getDisableCustomPlaybackForIOS10Plus:function(){return false},getFeatureFlags:function(){return {}},getLocale:function(){return 'en'},getNumRedirects:function(){return 1},getPlayerType:function(){return ''},getPlayerVersion:function(){return ''},getPpid:function(){return ''},isCookiesEnabled:function(){return false},setAutoPlayAdBreaks:noop,setCompanionBackfill:noop,setCookiesEnabled:noop,setDisableCustomPlaybackForIOS10Plus:noop,setFeatureFlags:noop,setLocale:noop,setNumRedirects:noop,setPlayerType:noop,setPlayerVersion:noop,setPpid:noop,setVpaidAllowed:noop,setVpaidMode:noop};
var ima={__cn:true,AdDisplayContainer:AdDisplayContainer,AdError:function(){},AdErrorEvent:AdErrorEvent,AdEvent:AdEvent,AdsLoader:AdsLoader,AdsManagerLoadedEvent:AdsManagerLoadedEvent,AdsRenderingSettings:AdsRenderingSettings,AdsRequest:AdsRequest,CompanionAdSelectionSettings:function(){},ImaSdkSettings:{CompanionBackfillMode:{},VpaidMode:{DISABLED:0,ENABLED:1,INSECURE:2}},OmidAccessMode:{},UiElements:{AD_ATTRIBUTION:'adAttribution',COUNTDOWN:'countdown'},ViewMode:{NORMAL:'normal',FULLSCREEN:'fullscreen'},settings:settings,VERSION:'3.517.2'};
window.google=window.google||{};window.google.ima=ima;
})();"#;

const APSTAG: &str = r#"(function(){'use strict';
var noop=function(){};
var w=window;var q=w.apstag&&w.apstag._Q;
w.apstag={_Q:[],init:noop,setDisplayBids:noop,targetingKeys:function(){return []},
fetchBids:function(cfg,cb){if(typeof cb==='function'){try{cb([])}catch(e){}}}};
})();"#;

const FINGERPRINTJS: &str = r#"(function(){'use strict';
var id='';for(var i=0;i<32;i++){id+=Math.floor(Math.random()*16).toString(16)}
var Fp=function(){};Fp.get=function(o,cb){if(typeof o==='function'){cb=o}if(typeof cb==='function'){setTimeout(function(){cb(id,[])},1)}};
Fp.getPromise=function(){return Promise.resolve([])};Fp.getV18=function(o,cb){Fp.get(o,cb)};
Fp.x64hash128=function(){return id};Fp.prototype={get:function(cb){setTimeout(function(){cb(id,[])},1)}};
window.Fingerprint2=Fp;
var agent={get:function(){return Promise.resolve({visitorId:id,confidence:{score:0.5},components:{}})}};
window.FingerprintJS={load:function(){return Promise.resolve(agent)},hashComponents:function(){return id}};
})();"#;

const PREBID: &str = "(function(){'use strict';window.canRunAds=true;window.isAdBlockActive=false;})();";

const PREVENT_FAB: &str = r#"(function(){'use strict';
var noop=function(){};
var Fab=function(){};Fab.prototype={check:noop,clearEvent:noop,emitEvent:noop,on:function(a,b){if(!a){b()}return this},onDetected:function(){return this},onNotDetected:function(f){f();return this},setOption:noop,options:{set:noop,get:noop}};
var fab=new Fab();
['FuckAdBlock','BlockAdBlock','SniffAdBlock'].forEach(function(n){try{Object.defineProperty(window,n,{value:Fab,writable:false})}catch(e){}});
['fuckAdBlock','blockAdBlock','sniffAdBlock'].forEach(function(n){try{Object.defineProperty(window,n,{value:fab,writable:false})}catch(e){}});
})();"#;

const GEMIUS: &str = r#"(function(){'use strict';
var noop=function(){};
['gemius_hit','gemius_event','pp_gemius_hit','pp_gemius_event'].forEach(function(n){window[n]=noop});
var P=function(){};P.prototype={newProgram:noop,newAd:noop,adEvent:noop,programEvent:noop,setVideoObject:noop};
window.GemiusPlayer=P;
})();"#;

const POPADS_NET: &str = r#"(function(){'use strict';
var id=Math.random().toString(36).slice(2);
['PopAds','popns'].forEach(function(n){try{Object.defineProperty(window,n,{get:function(){throw new ReferenceError(id)},set:function(){throw new ReferenceError(id)}})}catch(e){}});
var prev=window.onerror;window.onerror=function(m){if(typeof m==='string'&&m.indexOf(id)!==-1)return true;return typeof prev==='function'?prev.apply(this,arguments):false};
})();"#;

const VAST2: &str = r#"<?xml version="1.0" encoding="UTF-8"?><VAST version="2.0"></VAST>"#;
const VAST3: &str = r#"<?xml version="1.0" encoding="UTF-8"?><VAST version="3.0"></VAST>"#;
const VAST4: &str = r#"<?xml version="1.0" encoding="UTF-8"?><VAST version="4.0"></VAST>"#;
const VMAP: &str = r#"<?xml version="1.0" encoding="UTF-8"?><vmap:VMAP xmlns:vmap="http://www.iab.net/videosuite/vmap" version="1.0"></vmap:VMAP>"#;

/// Look up a redirect resource by its AdGuard name (uBO aliases included).
pub fn resource(name: &str) -> Option<Resource> {
    let n = name.trim().trim_start_matches("ubo-").to_ascii_lowercase();
    let js = |s: &'static str| Resource {
        content_type: "application/javascript; charset=utf-8",
        body: s.as_bytes(),
    };
    Some(match n.as_str() {
        "noopjs" | "noop.js" | "noop-0.1s.js" | "googletagmanager-gtm" | "googletagmanager_gtm.js"
        | "metrika-yandex-tag" | "metrika-yandex-watch" | "ati-smarttag"
        | "didomi-loader" | "scorecardresearch-beacon" | "naver-wcslog" | "matomo" => js(NOOP_JS),
        "googlesyndication-adsbygoogle" | "googlesyndication_adsbygoogle.js" => js(ADSBYGOOGLE),
        "google-analytics" | "google-analytics-ga" | "google-analytics_analytics.js"
        | "google-analytics_ga.js" => js(GOOGLE_ANALYTICS),
        "googletagservices-gpt" | "googletagservices_gpt.js" => js(GPT),
        "google-ima3" | "google-ima.js" | "google-ima3-dai" => js(IMA3),
        "amazon-apstag" | "amazon_apstag.js" => js(APSTAG),
        "fingerprintjs2" | "fingerprintjs3" | "fingerprint2.js" | "fingerprint3.js" => js(FINGERPRINTJS),
        "prebid-ads" | "prebid-ads.js" => js(PREBID),
        "prevent-fab-3.2.0" | "nofab.js" | "fuckadblock.js-3.2.0" | "prevent-bab" | "nobab.js" | "bab-defuser.js" => js(PREVENT_FAB),
        "gemius" => js(GEMIUS),
        "prevent-popads-net" | "popads.net.js" | "popads.js" => js(POPADS_NET),
        "nooptext" | "noop.txt" | "empty" => Resource { content_type: "text/plain; charset=utf-8", body: b"" },
        "noopcss" | "noop.css" => Resource { content_type: "text/css; charset=utf-8", body: b"" },
        "noopjson" | "noop.json" => Resource { content_type: "application/json; charset=utf-8", body: b"{}" },
        "noopframe" | "noop.html" => Resource {
            content_type: "text/html; charset=utf-8",
            body: b"<!DOCTYPE html><html><head></head><body></body></html>",
        },
        "1x1-transparent.gif" | "1x1.gif" => Resource { content_type: "image/gif", body: GIF_1X1 },
        "2x2-transparent.png" | "2x2.png" | "3x2-transparent.png" | "3x2.png" | "32x32-transparent.png"
        | "32x32.png" => Resource { content_type: "image/png", body: PNG_1X1 },
        "noopvast-2.0" => Resource { content_type: "application/xml", body: VAST2.as_bytes() },
        "noopvast-3.0" => Resource { content_type: "application/xml", body: VAST3.as_bytes() },
        "noopvast-4.0" => Resource { content_type: "application/xml", body: VAST4.as_bytes() },
        "noopvmap-1.0" => Resource { content_type: "application/xml", body: VMAP.as_bytes() },
        // Media stand-ins: an empty file makes the player treat the ad as
        // failed and continue with the content.
        "noopmp3-0.1s" | "noop-0.1s.mp3" => Resource { content_type: "audio/mpeg", body: b"" },
        "noopmp4-1s" | "noop-1s.mp4" => Resource { content_type: "video/mp4", body: b"" },
        _ => return None,
    })
}

/// The stand-in to use for a blocked request when no explicit `$redirect`
/// matched, chosen by the request's destination (Sec-Fetch-Dest). Scripts get
/// a no-op script so pages that test for a script's load event do not show
/// anti-adblock walls; frames get an empty page instead of an error page.
pub fn quiet_resource_for_dest(dest: &str) -> Option<Resource> {
    match dest {
        "script" => resource("noopjs"),
        "iframe" | "frame" => resource("noopframe"),
        "style" => resource("noopcss"),
        "image" => resource("1x1-transparent.gif"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_redirect_resources_exist() {
        for name in [
            "noopjs",
            "nooptext",
            "google-ima3",
            "googlesyndication-adsbygoogle",
            "noopmp4-1s",
            "google-analytics",
            "1x1-transparent.gif",
            "googletagservices-gpt",
            "noopjson",
            "noopframe",
            "noopvast-3.0",
            "amazon-apstag",
            "ubo-noop.js",
        ] {
            assert!(resource(name).is_some(), "{name}");
        }
        assert!(resource("does-not-exist").is_none());
    }

    #[test]
    fn png_and_gif_have_valid_signatures() {
        assert!(GIF_1X1.starts_with(b"GIF89a"));
        assert!(PNG_1X1.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}

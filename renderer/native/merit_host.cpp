// FIX9 separate EXE only. Original HTML in executable resources, never loaded in LARP.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <dcomp.h>
#include <shlwapi.h>
#include <wrl.h>
#include <WebView2.h>
#include <string>
#include <cwchar>
#include <cstdio>
#include <cstdlib>
#include <sstream>
#pragma comment(lib,"dcomp.lib")
#pragma comment(lib,"shlwapi.lib")
#pragma comment(lib,"ole32.lib")
#pragma comment(lib,"oleaut32.lib")
#pragma comment(lib,"version.lib")
#pragma comment(lib,"user32.lib")
#pragma comment(lib,"advapi32.lib")
#pragma comment(lib,"shell32.lib")
#pragma comment(lib,"WebView2LoaderStatic.lib")
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Callback;
namespace {
struct Bytes { const unsigned char* p; unsigned int n; };
struct Host {
    HWND hwnd=nullptr; bool started=false; unsigned long long request=0; int state=0; unsigned long long generation=0; HRESULT error=S_OK;
    Bytes shell{},ps{},xb{};
    ComPtr<ICoreWebView2Environment> env;
    ComPtr<ICoreWebView2Controller> controller;
    ComPtr<ICoreWebView2CompositionController> composition;
    ComPtr<ICoreWebView2> web;
    ComPtr<IDCompositionDevice> device;
    ComPtr<IDCompositionTarget> target;
    ComPtr<IDCompositionVisual> root, surface;
};
// UI thread owns this pointer; never destroy while asynchronous COM callbacks can reference it.
Host* g=nullptr;
HRESULT fail(Host* h,HRESULT e) { h->error=e; h->state=-1; if(h->hwnd) ShowWindow(h->hwnd,SW_HIDE); return S_OK; }
LRESULT CALLBACK WndProc(HWND w,UINT m,WPARAM a,LPARAM b) {
    if(m==WM_NCHITTEST)return HTTRANSPARENT;
    if(m==WM_MOUSEACTIVATE)return MA_NOACTIVATE;
    if(m==WM_ERASEBKGND)return 1;
    return DefWindowProcW(w,m,a,b);
}
HRESULT setup(Host* h, ICoreWebView2CompositionController* composition) {
    HRESULT hr=S_OK;
    if(!composition)return E_POINTER;
    h->composition=composition;
    if(FAILED(hr=h->composition.As(&h->controller)))return hr;
    if(FAILED(hr=h->controller->get_CoreWebView2(&h->web)))return hr;
    ComPtr<ICoreWebView2Controller2> c2;
    if(FAILED(hr=h->controller.As(&c2)))return hr;
    COREWEBVIEW2_COLOR clear={0,0,0,0};
    if(FAILED(hr=c2->put_DefaultBackgroundColor(clear)))return hr;
    ComPtr<ICoreWebView2Controller3> c3;
    if(SUCCEEDED(h->controller.As(&c3))){
        if(FAILED(hr=c3->put_ShouldDetectMonitorScaleChanges(FALSE)))return hr;
        if(FAILED(hr=c3->put_BoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS)))return hr;
        if(FAILED(hr=c3->put_RasterizationScale(1.0)))return hr;
    }else{return E_NOINTERFACE;}
    if(FAILED(hr=h->controller->put_ZoomFactor(1.0)))return hr;
    if(FAILED(hr=DCompositionCreateDevice(nullptr,IID_PPV_ARGS(&h->device))))return hr;
    if(FAILED(hr=h->device->CreateTargetForHwnd(h->hwnd,TRUE,&h->target)))return hr;
    if(FAILED(hr=h->device->CreateVisual(&h->root)))return hr;
    if(FAILED(hr=h->device->CreateVisual(&h->surface)))return hr;
    if(FAILED(hr=h->root->AddVisual(h->surface.Get(),FALSE,nullptr)))return hr;
    if(FAILED(hr=h->target->SetRoot(h->root.Get())))return hr;
    if(FAILED(hr=h->composition->put_RootVisualTarget(h->surface.Get())))return hr;
    if(FAILED(hr=h->device->Commit()))return hr;
    ComPtr<ICoreWebView2Settings> settings;
    if(SUCCEEDED(h->web->get_Settings(&settings))) {
        settings->put_AreDevToolsEnabled(FALSE);settings->put_AreDefaultContextMenusEnabled(FALSE);
        settings->put_IsZoomControlEnabled(FALSE);settings->put_IsStatusBarEnabled(FALSE);
        settings->put_AreDefaultScriptDialogsEnabled(FALSE);
    }
    EventRegistrationToken token{};
    // Intercept the virtual origin; never fetch or extract its HTML from disk.
    if(FAILED(hr=h->web->AddWebResourceRequestedFilter(L"*",COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)))return hr;
    if(FAILED(hr=h->web->add_WebResourceRequested(Callback<ICoreWebView2WebResourceRequestedEventHandler>([h](ICoreWebView2*,ICoreWebView2WebResourceRequestedEventArgs* args)->HRESULT{
        ComPtr<ICoreWebView2WebResourceRequest> request; LPWSTR uri=nullptr;
        if(FAILED(args->get_Request(&request))||FAILED(request->get_Uri(&uri)))return E_FAIL;
        std::wstring u(uri?uri:L"");CoTaskMemFree(uri);
        Bytes bytes{};
        if(u==L"https://meritline.invalid/host.html")bytes=h->shell;
        else if(u==L"https://meritline.invalid/playstation-renderer.html")bytes=h->ps;
        else if(u==L"https://meritline.invalid/xbox-renderer.html")bytes=h->xb;
        else if(u.rfind(L"data:",0)==0||u.rfind(L"blob:",0)==0||u.rfind(L"about:",0)==0)return S_OK;
        ComPtr<IStream> stream;
        if(bytes.p)stream.Attach(SHCreateMemStream(bytes.p,bytes.n));
        ComPtr<ICoreWebView2WebResourceResponse> response;
        auto r=h->env->CreateWebResourceResponse(stream.Get(),stream?200:403,stream?L"OK":L"Blocked",L"Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n",&response);
        return SUCCEEDED(r)?args->put_Response(response.Get()):r;
    }).Get(),&token)))return hr;
    if(FAILED(hr=h->web->add_NavigationStarting(Callback<ICoreWebView2NavigationStartingEventHandler>([](ICoreWebView2*,ICoreWebView2NavigationStartingEventArgs* args)->HRESULT{
        LPWSTR uri=nullptr; if(SUCCEEDED(args->get_Uri(&uri))){if(!uri||wcscmp(uri,L"https://meritline.invalid/host.html")!=0)args->put_Cancel(TRUE);CoTaskMemFree(uri);}return S_OK;
    }).Get(),&token)))return hr;
    h->web->add_NewWindowRequested(Callback<ICoreWebView2NewWindowRequestedEventHandler>([](ICoreWebView2*,ICoreWebView2NewWindowRequestedEventArgs* a)->HRESULT{a->put_Handled(TRUE);return S_OK;}).Get(),&token);
    if(FAILED(hr=h->web->add_WebMessageReceived(Callback<ICoreWebView2WebMessageReceivedEventHandler>([h](ICoreWebView2*,ICoreWebView2WebMessageReceivedEventArgs* args)->HRESULT{
        LPWSTR source=nullptr, msg=nullptr;args->get_Source(&source);
        if(source&&wcscmp(source,L"https://meritline.invalid/host.html")==0&&SUCCEEDED(args->TryGetWebMessageAsString(&msg))&&msg){
            if(wcscmp(msg,L"ready")==0&&h->state==0)h->state=1;
            else if(wcsncmp(msg,L"started:",8)==0&&_wcstoui64(msg+8,nullptr,10)==h->request&&h->state==2)h->started=true;
            else if(wcsncmp(msg,L"done:",5)==0&&_wcstoui64(msg+5,nullptr,10)==h->request&&h->state==2){h->state=3;ShowWindow(h->hwnd,SW_HIDE);}
            else if(wcscmp(msg,L"failed")==0)fail(h,E_FAIL);
        }CoTaskMemFree(source);CoTaskMemFree(msg);return S_OK;
    }).Get(),&token)))return hr;
    h->web->add_ProcessFailed(Callback<ICoreWebView2ProcessFailedEventHandler>([h](ICoreWebView2*,ICoreWebView2ProcessFailedEventArgs*)->HRESULT{return fail(h,E_FAIL);}).Get(),&token);
    RECT bounds{0,0,680,294};h->controller->put_Bounds(bounds);h->controller->put_IsVisible(TRUE);
    return h->web->Navigate(L"https://meritline.invalid/host.html");
}
}
extern "C" int merit_web_init(const unsigned char* shell,unsigned int sn,const unsigned char* ps,unsigned int pn,const unsigned char* xb,unsigned int xn,const wchar_t* profile){
    if(g)return g->state;
    g=new Host;auto h=g;h->shell={shell,sn};h->ps={ps,pn};h->xb={xb,xn};
    HRESULT hr=CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED);if(FAILED(hr)){fail(h,hr);return -1;}
    HINSTANCE inst=GetModuleHandleW(nullptr);WNDCLASSW wc{};wc.lpfnWndProc=WndProc;wc.hInstance=inst;wc.lpszClassName=L"MeritlineWebComposition";
    if(!RegisterClassW(&wc)&&GetLastError()!=ERROR_CLASS_ALREADY_EXISTS){fail(h,HRESULT_FROM_WIN32(GetLastError()));return -1;}
    h->hwnd=CreateWindowExW(WS_EX_TOPMOST|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_TRANSPARENT|WS_EX_NOREDIRECTIONBITMAP,wc.lpszClassName,L"Meritline notification",WS_POPUP,0,0,680,294,nullptr,nullptr,inst,nullptr);
    if(!h->hwnd){fail(h,HRESULT_FROM_WIN32(GetLastError()));return -1;}
    hr=CreateCoreWebView2EnvironmentWithOptions(nullptr,profile,nullptr,Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>([h](HRESULT e,ICoreWebView2Environment* env)->HRESULT{
        if(FAILED(e)||!env)return fail(h,FAILED(e)?e:E_POINTER);h->env=env;ComPtr<ICoreWebView2Environment3> e3;
        if(FAILED(e=h->env.As(&e3)))return fail(h,e);
        e=e3->CreateCoreWebView2CompositionController(h->hwnd,Callback<ICoreWebView2CreateCoreWebView2CompositionControllerCompletedHandler>([h](HRESULT r,ICoreWebView2CompositionController* c)->HRESULT{
            if(FAILED(r))return fail(h,r);r=setup(h,c);return FAILED(r)?fail(h,r):S_OK;
        }).Get());return FAILED(e)?fail(h,e):S_OK;
    }).Get());if(FAILED(hr)){fail(h,hr);return -1;}return 0;
}
extern "C" int merit_web_status(){return g?g->state:-1;}
extern "C" long merit_web_error(){return g?g->error:E_FAIL;}
extern "C" void merit_web_hide(){if(g&&g->hwnd)ShowWindow(g->hwnd,SW_HIDE);}
extern "C" int merit_web_place(int x,int y,int w,int h){
    if(!g||!g->controller||g->state<1||w<=0||h<=0)return 0;
    if(!SetWindowPos(g->hwnd,HWND_TOPMOST,x,y,w,h,SWP_NOACTIVATE|SWP_SHOWWINDOW))return 0;
    RECT r{0,0,w,h};if(FAILED(g->controller->put_Bounds(r)))return 0;
    g->controller->NotifyParentWindowPositionChanged();return 1;
}
extern "C" int merit_web_play(const wchar_t* script){
    if(!g||g->state!=1||!script)return 0;auto h=g;h->started=false;h->state=2;auto generation=++h->generation;
    HRESULT r=h->web->ExecuteScript(script,Callback<ICoreWebView2ExecuteScriptCompletedHandler>([h,generation](HRESULT e,LPCWSTR json)->HRESULT{
        if(generation==h->generation&&h->state==2&&(FAILED(e)||!json||wcscmp(json,L"true")!=0))return fail(h,FAILED(e)?e:E_FAIL);return S_OK;
    }).Get());if(FAILED(r)){fail(h,r);return 0;}return 1;
}
extern "C" void merit_web_stop(){
    if(!g)return;auto h=g;h->started=false;++h->generation;merit_web_hide();
    if(h->web&&(h->state==2||h->state==3)){h->web->ExecuteScript(L"window.meritlineHostClear()",nullptr);h->state=1;}
}

// The EXE uses only its own DirectComposition device, STA and browser runtime.
static Bytes resource(int id){
    HMODULE m=GetModuleHandleW(nullptr);HRSRC r=FindResourceW(m,MAKEINTRESOURCEW(id),MAKEINTRESOURCEW(10));
    if(!r)return {};HGLOBAL data=LoadResource(m,r);if(!data)return {};
    return {static_cast<const unsigned char*>(LockResource(data)),SizeofResource(m,r)};
}
static void report_event(const char* s){std::puts(s);std::fflush(stdout);}
static void event_id(const char* kind,unsigned long long id){std::printf("%s %llu\n",kind,id);std::fflush(stdout);}
static std::wstring widen(const std::string& s){int n=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),(int)s.size(),nullptr,0);if(n<=0)return {};std::wstring w(n,L'\0');MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,s.data(),(int)s.size(),w.data(),n);return w;}
int wmain(int argc,wchar_t** argv){
    if(argc!=4){report_event("FAIL");return 2;}
    SetHandleInformation(GetStdHandle(STD_INPUT_HANDLE),HANDLE_FLAG_INHERIT,0);
    SetHandleInformation(GetStdHandle(STD_OUTPUT_HANDLE),HANDLE_FLAG_INHERIT,0);
    SetHandleInformation(GetStdHandle(STD_ERROR_HANDLE),HANDLE_FLAG_INHERIT,0);
    // HUB20: the separate host owns physical-pixel geometry, not the LARP process.
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    if(!AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(),DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)){
        if(!SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)){report_event("FAIL");return 2;}
    }
    DWORD pid=wcstoul(argv[1],nullptr,10);HWND game=reinterpret_cast<HWND>(static_cast<UINT_PTR>(_wcstoui64(argv[2],nullptr,10)));
    HANDLE parent=OpenProcess(SYNCHRONIZE,FALSE,pid);DWORD owner=0;GetWindowThreadProcessId(game,&owner);
    if(!parent||owner!=pid){if(parent)CloseHandle(parent);report_event("FAIL");return 2;}
    // argv[3] is the persistent profile under the reserved slot. Keep the
    // independent host lease until process termination (even if the game dies).
    std::wstring profile(argv[3]);
    auto slash=profile.find_last_of(L"\\/");
    HANDLE lease=INVALID_HANDLE_VALUE;
    // Older clients passed a temporary profile. Tolerate either layout.
    if(slash!=std::wstring::npos){
        std::wstring lock=profile.substr(0,slash)+L"\\host.lock";
        lease=CreateFileW(lock.c_str(),GENERIC_READ|GENERIC_WRITE,0,nullptr,OPEN_ALWAYS,FILE_ATTRIBUTE_NORMAL,nullptr);
    }
    if(lease==INVALID_HANDLE_VALUE){CloseHandle(parent);report_event("FAIL");return 2;}
    unsigned long long active=0;bool ready=false,started=false;auto deadline=GetTickCount64()+22000;std::string pending;HANDLE input=GetStdHandle(STD_INPUT_HANDLE);
    auto finish=[&](int code){
        merit_web_hide();if(active)event_id("FAIL",active);
        if(g&&g->controller)g->controller->Close();
        // Keep the lease until OS process teardown; do not race a new session.
        CloseHandle(parent);return code;
    };
    Bytes shell=resource(101),ps=resource(102),xb=resource(103);
    if(!shell.p||!ps.p||!xb.p||merit_web_init(shell.p,shell.n,ps.p,ps.n,xb.p,xb.n,argv[3])<0)return finish(2);
    // Positions are normalized to the game client in millionths. Convert in this
    // PMv2 process so Windows DPI virtualization cannot displace console toasts.
    constexpr int unit=1000000;
    int nx=0,ny=0,nw=0,nh=0,ncorner=0;
    int lastX=0,lastY=0,lastW=0,lastH=0,lastCorner=-1;
    auto refresh_place=[&](bool force){
        RECT client{};
        if(!GetClientRect(game,&client))return false;
        POINT tl{client.left,client.top},br{client.right,client.bottom};
        if(!ClientToScreen(game,&tl)||!ClientToScreen(game,&br))return false;
        int cw=br.x-tl.x,ch=br.y-tl.y;
        if(cw<=0||ch<=0||cw>32768||ch>32768)return false;
        int x=tl.x+MulDiv(nx,cw,unit),y=tl.y+MulDiv(ny,ch,unit);
        int w=tl.x+MulDiv(nx+nw,cw,unit)-x,h=tl.y+MulDiv(ny+nh,ch,unit)-y;
        if(w<=0||h<=0||w>16384||h>16384)return false;
        if(!force&&x==lastX&&y==lastY&&w==lastW&&h==lastH&&ncorner==lastCorner)return true;
        if(!merit_web_place(x,y,w,h))return false;
        if(force||ncorner!=lastCorner){
            static const wchar_t* names[]={L"top-left",L"top-center",L"top-right",L"bottom-left",L"bottom-center",L"bottom-right"};
            std::wstring js=L"window.meritlineHostCorner(\"";js+=names[ncorner];js+=L"\")";
            if(FAILED(g->web->ExecuteScript(js.c_str(),nullptr)))return false;
        }
        lastX=x;lastY=y;lastW=w;lastH=h;lastCorner=ncorner;
        std::printf("HUB20_GEOMETRY dpi=%u client=%d,%d,%d,%d toast=%d,%d,%d,%d corner=%d\n",GetDpiForWindow(game),tl.x,tl.y,cw,ch,x,y,w,h,ncorner);std::fflush(stdout);
        return true;
    };
    auto place=[&](int x,int y,int w,int h,int corner,bool force){
        if(x<0||y<0||x>unit||y>unit||w<=0||h<=0||w>unit-x||h>unit-y||corner<0||corner>5)return false;
        nx=x;ny=y;nw=w;nh=h;ncorner=corner;
        return refresh_place(force);
    };
    for(;;){
        MSG msg{};while(PeekMessageW(&msg,nullptr,0,0,PM_REMOVE)){if(msg.message==WM_QUIT)return finish(2);TranslateMessage(&msg);DispatchMessageW(&msg);}
        if(WaitForSingleObject(parent,0)!=WAIT_TIMEOUT||!IsWindow(game))return finish(0);
        int state=merit_web_status();if(state<0){std::printf("HRESULT=0x%08lX\n",static_cast<unsigned long>(merit_web_error()));return finish(2);}
        if(!ready&&state==1){ready=true;report_event("READY");}
        if(!ready&&GetTickCount64()>=deadline)return finish(2);
        if(active){
            if(GetForegroundWindow()!=game){merit_web_stop();event_id("CANCEL",active);active=0;}
            else if(state==3){merit_web_stop();event_id("DONE",active);active=0;}
            else if(GetTickCount64()>=deadline){merit_web_stop();event_id("FAIL",active);active=0;}
            else if(!refresh_place(false)){merit_web_stop();event_id("CANCEL",active);active=0;}
            else if(!started&&g->started){started=true;event_id("START",active);}
        }
        DWORD available=0;if(!PeekNamedPipe(input,nullptr,0,nullptr,&available,nullptr))return finish(0);
        while(available){char buf[4096];DWORD n=0;if(!ReadFile(input,buf,available<sizeof(buf)?available:sizeof(buf),&n,nullptr)||!n)return finish(0);
            pending.append(buf,n);if(pending.size()>262144)return finish(2);
            size_t at;while((at=pending.find('\n'))!=std::string::npos){
                std::istringstream line(pending.substr(0,at));pending.erase(0,at+1);std::string command;unsigned long long id=0;line>>command;
                if(command=="QUIT")return finish(0);
                if(!(line>>id)||!id)continue;
                if(command=="STOP"){if(active==id){merit_web_stop();active=0;}continue;}
                int x,y,w,h,corner;if(!(line>>x>>y>>w>>h>>corner))continue;
                if(command=="PLACE"){if(active==id&&!place(x,y,w,h,corner,false))return finish(2);continue;}
                if(command!="PLAY")continue;
                if(active){merit_web_stop();event_id("CANCEL",active);active=0;}
                if(!ready||GetForegroundWindow()!=game){event_id("CANCEL",id);continue;}
                std::string script;std::getline(line,script);auto ws=widen(script);active=id;g->request=id;started=false;deadline=GetTickCount64()+25000;
                if(ws.empty()||!place(x,y,w,h,corner,true)||!merit_web_play(ws.c_str()))return finish(2);
            }
            if(!PeekNamedPipe(input,nullptr,0,nullptr,&available,nullptr))return finish(0);
        }
        MsgWaitForMultipleObjects(1,&parent,FALSE,active?8:25,QS_ALLINPUT);
    }
}
